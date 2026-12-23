//! The ledger of shadow mode: a projection of the facts that a shadow decision needs and of the
//! decisions made.
//!
//! It reads four kinds: `run.started` (the project of a run), `agent.started` (the run, the name
//! and the role of an agent, with the session that hosts it where a harness started it inside the
//! session of another agent), `session.started` (the harness and the workspace of a session, with
//! the node and the time of its envelope) and `placement.decided` (the decisions of a session and
//! of the workers hosted in it, at every level). An event that this build cannot read gives
//! nothing.
//!
//! **The order of arrival.** The ledger keeps everything by id in `BTreeMap`s, so its state
//! depends on the set of events and never on their order (the rule of
//! `hive_store::contract::Projection`). Where the log holds two events of one fact under two ids,
//! such as two starts of one session or two starts of one run, the earlier stands, by the time of
//! each event and then by its id, as the tree takes them. A start that a harness reports again for
//! a session that it takes up, as at a resume, is such a later start and changes nothing.
//!
//! **An event that comes again** in place of the earlier event of its id is taken in place where
//! the ledger took no facts of that id: it is applied where the ledger reads its kind, and left
//! where it does not, or where this build cannot read it. So a hook sent again, or a spool drained
//! twice, rebuilds nothing, as almost every such event is of a kind the ledger does not read. The
//! ledger keeps the ids of the events whose facts it took to tell them. The hook and the
//! transcript of a session both give its start and the starts of its workers, so such a start is
//! taken in place too where it is the only one of its agent or of its session, as it is wherever a
//! harness reports it: then the ledger keeps nothing of a start but what the earlier text gave
//! ([`Parted::takes_again`]). Of two starts it keeps only the fact that stands and cannot take one
//! back, so it leaves any other event that comes again in place of one whose facts it took
//! (`Projection::replace` says `false`), and has the group of that event taken again from the log
//! instead: it forgets the group, and the events of the group give it
//! once more ([`Parted::step_back`]). It forgets with it each agent that a start in a run of the
//! group named, also where nobody says that the agent is of the group. A writer is then given each
//! subject of the group that waits again, as after a rebuild, and with them each worker that is
//! hosted in a session of the group and started outside it. Two cases are left to a rebuild, since
//! the events of the group do not give all that would be forgotten: an agent of the group that also
//! started in a run outside it, and one that is hosted in a session outside it of which the ledger
//! holds a start or a decision.
//!
//! **A subject** is what one decision is for: a session with its own agent, or a worker hosted in
//! a session with that session. A `placement.decided` is for the agent of its envelope in the
//! session of its envelope, so the ledger keeps every decision under the pair of the two, and
//! whether a pair is a session's own or a worker's follows from the start of the session.
//!
//! **The decision of a subject** is its first `placement.decided`, of any level, in the order of
//! the route `router.sessions` of the API: the earliest by its time, and of those at one time the
//! one whose id is the least, as the texts of two ids compare, which is the order of their bytes.
//! A subject with a decision of any level waits for no shadow decision: one that Hive placed at
//! `enforce` was decided before it started. [`Ledger::twice`] counts the subjects with more than
//! one decision at the level `shadow`, which no writer writes: a fault, which neither the route
//! nor the report shows. The ledger keeps the count as it takes each decision, so reading it costs
//! nothing however long the log is. The tests read the count, and the daemon's diagnostics name it
//! where it rises above nothing (D19 of B19).
//!
//! **What a writer has not taken yet.** A writer of shadow mode decides at each job of the daemon,
//! so what it reads of the ledger must not grow with the log: it takes from the ledger the
//! subjects that came to wait for a decision, or whose facts came, since it last took
//! ([`Ledger::take_fresh`]), and never reads the subjects that wait from before, such as those
//! that the router refused. The ledger keeps such marks from the first take on, and only then: a
//! ledger that no writer takes from, as the one the route reads, keeps none. A subject whose facts
//! are not all taken yet waits under the fact that it lacks, and comes again when that fact comes.
//! The marks are no part of what the ledger answers, and a rebuild marks every subject that waits
//! again.
//!
//! **A worker hosted in a session**, which a harness started inside the session of another agent,
//! has an `agent.started` that names the session that hosts it, and no session of its own. It is
//! decided once, at its own start, as a session is at its start (D17 of B19): it waits for its
//! start, the start of its run and the start of the session that hosts it, whose harness, node and
//! workspace it shares, and its role is the name that the harness reported for it.
//!
//! **The fold.** The ledger parts its state by group ([`Parted`]), as the tree does: as a group
//! folds, it forgets every run, agent and session of the group and what it holds of them alone,
//! so that the memory of the daemon grows with what stands and never with the log
//! (`docs/concepts/storage.md`, Retention). Each fact is kept under what its event is of, and goes
//! with it: the project of a run with the run, the start of an agent with the agent, the start and
//! the decisions of a session with the session, and the id of each event whose facts it took with
//! the run, the agent or the session of the fact. A session's own subject waits by the start of the
//! session and goes with it. A worker hosted in a session waits by its own start and goes with its
//! agent: where the session that hosts it folds while the worker stands, the worker waits again,
//! since the ledger then holds no decision of it, and no writer is given it while the ledger holds
//! no start of that session. So what the ledger holds after a fold is what it holds of the events
//! of the groups that stand, whatever folded before, and a group that comes back is taken again
//! from its events. The ledger names no group and keeps no record of one. The subjects decided
//! twice ([`Ledger::twice`]) are kept through a fold, as the faults that they are, so that a group
//! that comes back is not counted again: they grow with the faults and never with the sessions.
//! Where a decision of a folded group comes again elsewhere, that group comes back without it, and
//! its subjects are counted from the decisions that it still holds ([`Parted::takes_again`]).

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::placement::{Decided, Level};
use hive_core::event::{Data, Event, EventId, ReadEvent};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::name::{AgentName, HarnessName};
use hive_core::placement::{Placement, PlacementFields};
use hive_core::spine::{AgentRole, Hosting};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Before, Group, Key, Parted};
use uuid::Uuid;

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
    /// The time of its start.
    pub at: Timestamp,
    /// The session that hosts it, where a harness started it inside the session of another agent:
    /// the session that the harness reported it in, where it is hosted in a session
    /// (`Hosting::InSession`). A worker with a session of its own is decided at that session's
    /// start, and has none here.
    pub host: Option<SessionId>,
}

/// What one decision is for: a session, with its own agent or with a worker hosted in it
/// (the module doc).
pub type Subject = (SessionId, AgentId);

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

/// The projection of shadow mode. Two ledgers are equal where they hold the same facts and
/// decisions: what a writer has not taken yet is no part of what a ledger answers (the module doc).
#[derive(Clone, Debug, Default, Eq)]
pub struct Ledger {
    /// The project of each run, from the start that stands.
    runs: BTreeMap<RunId, (Point, ProjectId)>,
    /// What the start of each agent that stands says.
    agents: BTreeMap<AgentId, (Point, AgentFacts)>,
    /// What the start of each session that stands says.
    starts: BTreeMap<SessionId, (Point, StartFacts)>,
    /// The run, and the session that hosts it, of every start of each agent, whether it stands or
    /// not.
    started: BTreeMap<AgentId, BTreeSet<(RunId, Option<SessionId>)>>,
    /// Every decision of each session, by the agent it is for and by its point.
    decisions: BTreeMap<SessionId, BTreeMap<AgentId, BTreeMap<Point, Decided>>>,
    /// The subjects whose start the ledger took and that have no decision, by their sessions, so
    /// that [`Ledger::pending`] reads no other. It follows from the maps above, whatever the order
    /// of the events, and holds no session without a subject.
    undecided: BTreeMap<SessionId, BTreeSet<AgentId>>,
    /// The ids of the events whose facts the ledger took, by their bytes: the read events of the
    /// kinds it reads. An event that comes again in place of one of them is left to a rebuild
    /// (the module doc).
    taken: BTreeSet<[u8; 16]>,
    /// The same ids by what each event is of, so that a fold forgets them by group (the module
    /// doc, The fold).
    owned: BTreeMap<Owner, BTreeSet<[u8; 16]>>,
    /// The subjects that hold more than one decision at the level `shadow` ([`Ledger::twice`]),
    /// kept as each decision is taken and through a fold.
    twice: BTreeSet<Subject>,
    /// What a writer has not taken yet, from its first take on, and `None` before (the module doc,
    /// What a writer has not taken yet).
    marks: Option<Marks>,
}

impl PartialEq for Ledger {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            runs,
            agents,
            starts,
            started,
            decisions,
            undecided,
            taken,
            owned,
            twice,
            marks: _,
        } = self;
        *runs == other.runs
            && *agents == other.agents
            && *starts == other.starts
            && *started == other.started
            && *decisions == other.decisions
            && *undecided == other.undecided
            && *taken == other.taken
            && *owned == other.owned
            && *twice == other.twice
    }
}

/// What a writer has not taken yet of a ledger ([`Ledger::take_fresh`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Marks {
    /// The subjects that came to wait, or whose facts came, since the writer last took.
    fresh: BTreeSet<Subject>,
    /// The subjects decided since the writer last took.
    decided: BTreeSet<Subject>,
    /// The subjects whose facts were not all taken when the writer last took, by the fact that
    /// each lacks.
    lacking: BTreeMap<Lacked, BTreeSet<Subject>>,
}

/// A fact that a subject lacks: the start of a run, of an agent or of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Lacked {
    Run(RunId),
    Agent(AgentId),
    Session(SessionId),
}

/// What the event of a fact is of, under which the ledger keeps it and forgets it with its group
/// (the module doc, The fold): the run of a start of a run, the agent of a start of an agent, and
/// the session of a start of a session or of a decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    Run(RunId),
    Agent(AgentId),
    Session(SessionId),
}

/// What a writer takes from a ledger ([`Ledger::take_fresh`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fresh {
    /// The facts of the subjects that came to wait for a decision since the writer last took, or
    /// whose facts came since, in the order of their session ids and then of their agents.
    pub pending: Vec<Facts>,
    /// The subjects that a decision came for since the writer last took, in the same order.
    pub decided: Vec<Subject>,
    /// Whether this is the first take from the ledger, which gives every subject that waits and no
    /// decision: a writer then forgets what it kept of the subjects that the ledger holds decided.
    pub first: bool,
}

/// Keeps a fact under its key where no fact of an earlier point stands there.
fn keep<K: Ord, V>(facts: &mut BTreeMap<K, (Point, V)>, key: K, point: Point, fact: V) {
    if facts.get(&key).is_none_or(|(held, _)| point < *held) {
        facts.insert(key, (point, fact));
    }
}

/// How many of the decisions of a subject are at the level `shadow`.
fn shadow(points: &BTreeMap<Point, Decided>) -> usize {
    (points.values())
        .filter(|decided| decided.level == Level::Shadow)
        .count()
}

/// A session as its start found it: its harness, its node and its workspace, observed, with no
/// model, no effort and no account, since the decision reads none of them.
fn found(start: &StartFacts) -> Placement {
    Placement::new(PlacementFields::Observed {
        harness: start.harness.clone(),
        node: start.node,
        workspace: start.workspace,
        model: None,
        effort: None,
        account: None,
    })
    .unwrap_or_else(|broken| panic!("an observed placement keeps every rule: {broken}"))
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
        Some(Facts {
            session,
            agent: start.agent,
            run: agent.run,
            project: *project,
            started_at: start.at,
            role: agent.role.clone(),
            found: found(start),
        })
    }

    /// The facts of a worker hosted in a session, where its start, its run's start and the start
    /// of the session that hosts it are all taken: the session is the host's, found as the host's
    /// start found it, and the time and the role are the worker's own.
    pub fn worker_facts(&self, worker: AgentId) -> Option<Facts> {
        let (_, agent) = self.agents.get(&worker)?;
        let session = agent.host?;
        let (_, start) = self.starts.get(&session)?;
        let (_, project) = self.runs.get(&agent.run)?;
        Some(Facts {
            session,
            agent: worker,
            run: agent.run,
            project: *project,
            started_at: agent.at,
            role: agent.role.clone(),
            found: found(start),
        })
    }

    /// The facts of a subject: of the session, where the agent is the agent of its start, and of
    /// a worker hosted in it otherwise.
    pub fn subject_facts(&self, (session, agent): Subject) -> Option<Facts> {
        match self.facts(session) {
            Some(facts) if facts.agent == agent => Some(facts),
            _ => self
                .worker_facts(agent)
                .filter(|facts| facts.session == session),
        }
    }

    /// The facts of every subject whose facts are known and that has no decision, sessions and
    /// workers hosted in them alike, in the order of their session ids and then of their agents.
    pub fn pending(&self) -> Vec<Facts> {
        self.undecided
            .iter()
            .flat_map(|(session, agents)| agents.iter().map(|agent| (*session, *agent)))
            .filter_map(|subject| self.subject_facts(subject))
            .collect()
    }

    /// Whether a subject waits for a decision.
    fn waits(&self, (session, agent): Subject) -> bool {
        self.undecided
            .get(&session)
            .is_some_and(|agents| agents.contains(&agent))
    }

    /// Takes a subject out of those that wait, and its session where it has none left.
    fn unwait(&mut self, (session, agent): Subject) {
        if let Some(agents) = self.undecided.get_mut(&session) {
            agents.remove(&agent);
            if agents.is_empty() {
                self.undecided.remove(&session);
            }
        }
    }

    /// The decision of a subject that stands, with the id of its event: the first by its time and
    /// then by its id.
    pub fn decided(&self, (session, agent): Subject) -> Option<(EventId, &Decided)> {
        self.decisions
            .get(&session)
            .and_then(|agents| agents.get(&agent))
            .and_then(|decided| decided.iter().next())
            .map(|((_, id), decided)| (*id, decided))
    }

    /// The decision of a session that stands: the decision of the agent of its start, and never
    /// one of a worker hosted in it. `None` where the ledger took no start of the session.
    pub fn decision(&self, session: SessionId) -> Option<(EventId, &Decided)> {
        let start = self.start(session)?;
        self.decided((session, start.agent))
    }

    /// The decisions of the workers hosted in a session: for each agent other than the agent of
    /// its start that a decision of the session is for, the first, in the order of the agents.
    /// Empty where the ledger took no start of the session.
    pub fn workers(&self, session: SessionId) -> Vec<(AgentId, EventId, &Decided)> {
        let Some(start) = self.start(session) else {
            return Vec::new();
        };
        self.decisions
            .get(&session)
            .into_iter()
            .flat_map(|agents| agents.iter())
            .filter(|(agent, _)| **agent != start.agent)
            .filter_map(|(agent, decided)| {
                decided
                    .iter()
                    .next()
                    .map(|((_, id), decided)| (*agent, *id, decided))
            })
            .collect()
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

    /// The subjects with more than one decision at the level `shadow`: a fault, which no route
    /// and no report carries. The ledger keeps the subjects as it takes each decision, and keeps
    /// them through a fold, so the count is of every subject that the log holds decided twice and
    /// counts a group that comes back once (the module doc, The fold). The tests read it, and the
    /// daemon's diagnostics name it where it rises above nothing (D19 of B19).
    pub fn twice(&self) -> u64 {
        u64::try_from(self.twice.len()).unwrap_or(u64::MAX)
    }

    /// What a writer has not taken yet (the module doc): the facts of the subjects that came to
    /// wait for a decision since the writer last took, or whose facts came since, and the subjects
    /// decided since. The first take gives every subject that waits, and a take after a rebuild
    /// gives them all again. A subject whose facts are not all taken is kept back, and comes in a
    /// later take once the fact that it lacks came. What a take costs grows with what it gives,
    /// and never with the subjects that wait from before.
    pub fn take_fresh(&mut self) -> Fresh {
        let first = self.marks.is_none();
        let mut marks = self.marks.take().unwrap_or_else(|| Marks {
            fresh: self
                .undecided
                .iter()
                .flat_map(|(session, agents)| agents.iter().map(|agent| (*session, *agent)))
                .collect(),
            ..Marks::default()
        });
        let mut pending = Vec::new();
        for subject in core::mem::take(&mut marks.fresh) {
            if !self.waits(subject) {
                continue;
            }
            match self.subject_facts(subject) {
                Some(facts) => pending.push(facts),
                None => {
                    marks
                        .lacking
                        .entry(self.lacked(subject))
                        .or_default()
                        .insert(subject);
                }
            }
        }
        let decided = core::mem::take(&mut marks.decided).into_iter().collect();
        self.marks = Some(marks);
        Fresh {
            pending,
            decided,
            first,
        }
    }

    /// The fact that a waiting subject whose facts are not all taken lacks first: as the session's
    /// own subject, the start of its agent and then of the agent's run; as a worker hosted in the
    /// session, the start of the worker that names the session as its host, then of the session,
    /// then of the run.
    fn lacked(&self, (session, agent): Subject) -> Lacked {
        let own = self
            .starts
            .get(&session)
            .is_some_and(|(_, start)| start.agent == agent);
        match self.agents.get(&agent) {
            Some((_, facts)) if own || facts.host == Some(session) => {
                if own || self.starts.contains_key(&session) {
                    Lacked::Run(facts.run)
                } else {
                    Lacked::Session(session)
                }
            }
            _ => Lacked::Agent(agent),
        }
    }

    /// Marks again the subjects that lacked `fact`, which came.
    fn came(&mut self, fact: Lacked) {
        if let Some(marks) = &mut self.marks
            && let Some(subjects) = marks.lacking.remove(&fact)
        {
            marks.fresh.extend(subjects);
        }
    }

    /// Takes the facts of one event that this build reads, and says what the event is of, or
    /// `None` where it took no fact of it. The depth of each kind gives its envelope the ids that
    /// the ledger keys it by, so an event of a kind that the ledger reads always names them.
    fn take(&mut self, event: &Event) -> Option<Owner> {
        let point = (event.at, event.id);
        match (&event.data, event.run, event.agent, event.session) {
            (Data::RunStarted(started), Some(run), _, _) => {
                keep(&mut self.runs, run, point, started.project);
                self.came(Lacked::Run(run));
                Some(Owner::Run(run))
            }
            (Data::AgentStarted(started), Some(run), Some(agent), _) => {
                let host = started
                    .worker
                    .as_ref()
                    .filter(|_| started.hosting == Hosting::InSession)
                    .map(|worker| worker.session);
                let facts = AgentFacts {
                    run,
                    name: started.name.clone(),
                    role: started.role.clone(),
                    at: event.at,
                    host,
                };
                keep(&mut self.agents, agent, point, facts);
                (self.started.entry(agent).or_default()).insert((run, host));
                self.came(Lacked::Agent(agent));
                if let Some(session) = host {
                    self.wait((session, agent));
                }
                Some(Owner::Agent(agent))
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
                self.came(Lacked::Session(session));
                self.wait((session, agent));
                Some(Owner::Session(session))
            }
            (Data::PlacementDecided(decided), _, Some(agent), Some(session)) => {
                let points = self
                    .decisions
                    .entry(session)
                    .or_default()
                    .entry(agent)
                    .or_default();
                let before = shadow(points);
                points.insert(point, decided.clone());
                // A decision is only added here, so the count of a subject only rises: an event that
                // comes again in place of one is left to a rebuild (the module doc). A subject that
                // comes back with its group is in the set already.
                if before <= 1 && shadow(points) > 1 {
                    self.twice.insert((session, agent));
                }
                self.unwait((session, agent));
                if let Some(marks) = &mut self.marks {
                    marks.decided.insert((session, agent));
                }
                Some(Owner::Session(session))
            }
            _ => None,
        }
    }

    /// Forgets the start and the decisions of a session, its own subject and the ids that it
    /// took of it. A worker hosted in it that stands waits again, as the ledger then holds no
    /// decision of it (the module doc, The fold).
    fn forget_session(&mut self, session: SessionId) {
        self.starts.remove(&session);
        let decided = self.decisions.remove(&session).unwrap_or_default();
        let hosted = |agent: &AgentId| {
            (self.started.get(agent)).is_some_and(|starts| {
                let mut hosts = starts.iter().map(|(_, host)| *host);
                hosts.any(|host| host == Some(session))
            })
        };
        let undecided = self.undecided.remove(&session).unwrap_or_default();
        let waiting: BTreeSet<AgentId> = (undecided.into_iter())
            .chain(decided.into_keys())
            .filter(hosted)
            .collect();
        if !waiting.is_empty() {
            self.undecided.insert(session, waiting);
        }
        self.forget_taken(Owner::Session(session));
    }

    /// Forgets the start of an agent, the subject of a worker that it is, and the ids that it took
    /// of it.
    fn forget_agent(&mut self, agent: AgentId) {
        self.agents.remove(&agent);
        for (_, host) in self.started.remove(&agent).unwrap_or_default() {
            if let Some(host) = host {
                self.unwait((host, agent));
            }
        }
        self.forget_taken(Owner::Agent(agent));
    }

    /// Whether the events of a group give again all that the ledger forgets with it (the module
    /// doc, An event that comes again).
    fn comes_again_with(&self, group: &Group) -> bool {
        let stands = |session: &SessionId| {
            self.starts.contains_key(session) || self.decisions.contains_key(session)
        };
        (group.agents.iter())
            .filter_map(|agent| self.started.get(agent))
            .flatten()
            .all(|(run, host)| {
                let host_comes =
                    host.is_none_or(|host| group.sessions.contains(&host) || !stands(&host));
                group.runs.contains(run) && host_comes
            })
    }

    /// Takes the start of an agent or of a session that comes again in place of the earlier text of
    /// its id, which started the same one, where the ledger took no other start of it: what the
    /// earlier text gave is then all that it keeps of a start, and goes. A writer is given again
    /// what waits by that start, as it may say another role, harness or workspace. Says whether it
    /// did.
    fn starts_again(&mut self, stored: &Stored) -> bool {
        let ReadEvent::Read(event) = &stored.event else {
            return false;
        };
        let owner = match (&event.data, event.agent, event.session) {
            (Data::AgentStarted(_), Some(agent), _) => Owner::Agent(agent),
            (Data::SessionStarted(_), _, Some(session)) => Owner::Session(session),
            _ => return false,
        };
        // It keeps the ids of the decisions of a session beside those of its starts.
        let decided = match owner {
            Owner::Session(session) => (self.decisions.get(&session).into_iter())
                .flat_map(BTreeMap::values)
                .map(BTreeMap::len)
                .sum(),
            _ => 0,
        };
        let sole = (self.owned.get(&owner))
            .is_some_and(|ids| ids.len() == 1 + decided && ids.contains(event.id.as_bytes()));
        // A session that hosts an agent and is its own waits by the start of either. No adapter
        // gives one: the id of a worker is made from the session that hosts it.
        let own = match owner {
            Owner::Agent(agent) => (self.started.get(&agent).into_iter().flatten())
                .filter_map(|(_, host)| self.starts.get(host.as_ref()?))
                .any(|(_, start)| start.agent == agent),
            _ => false,
        };
        if !sole || own {
            return false;
        }
        if let Some(marks) = &mut self.marks {
            match owner {
                Owner::Session(session) => {
                    let agents = self.undecided.get(&session).into_iter().flatten();
                    marks.fresh.extend(agents.map(|agent| (session, *agent)));
                }
                Owner::Agent(agent) => {
                    let of_it = self.undecided.iter();
                    let of_it = of_it.filter(|(_, agents)| agents.contains(&agent));
                    marks
                        .fresh
                        .extend(of_it.map(|(session, _)| (*session, agent)));
                }
                Owner::Run(_) => {}
            }
        }
        match owner {
            Owner::Agent(agent) => self.forget_agent(agent),
            Owner::Session(session) => drop(self.starts.remove(&session)),
            Owner::Run(_) => {}
        }
        self.apply(stored);
        true
    }

    /// Forgets the ids of the events of one owner whose facts the ledger took.
    fn forget_taken(&mut self, owner: Owner) {
        for id in self.owned.remove(&owner).unwrap_or_default() {
            self.taken.remove(&id);
        }
    }

    /// Marks a subject whose start the ledger took as waiting, where it has no decision, and as
    /// fresh for a writer.
    fn wait(&mut self, subject: Subject) {
        if self.decided(subject).is_none() {
            self.undecided
                .entry(subject.0)
                .or_default()
                .insert(subject.1);
            if let Some(marks) = &mut self.marks {
                marks.fresh.insert(subject);
            }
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
        if let ReadEvent::Read(event) = &event.event
            && let Some(owner) = self.take(event)
        {
            let id = *event.id.as_bytes();
            self.taken.insert(id);
            self.owned.entry(owner).or_default().insert(id);
        }
    }

    /// Takes in place an event that comes again in place of one whose facts the ledger did not
    /// take, applied where the ledger reads its kind, and leaves any other to a rebuild (the
    /// module doc).
    fn replace(&mut self, event: &Stored) -> bool {
        if self.taken.contains(event.event.id().as_bytes()) {
            return false;
        }
        if self.reads().takes(event) {
            self.apply(event);
        }
        true
    }

    /// Forgets every event, and where a writer takes from the ledger, keeps its marks from
    /// nothing, so that what the rebuild takes marks every subject that waits again.
    fn reset(&mut self) {
        let marks = self.marks.as_ref().map(|_| Marks::default());
        *self = Self {
            marks,
            ..Self::default()
        };
    }
}

/// The ledger parts its state by the runs, the agents and the sessions of a group, as the module
/// says. It names no group.
impl Parted for Ledger {
    /// Forgets every session, agent and run of the group, and what it holds of them alone. What a
    /// writer has not taken yet of them goes too.
    fn forget(&mut self, group: &Group) {
        for session in &group.sessions {
            self.forget_session(*session);
        }
        for agent in &group.agents {
            self.forget_agent(*agent);
        }
        for run in &group.runs {
            self.runs.remove(run);
            self.forget_taken(Owner::Run(*run));
        }
        if let Some(marks) = &mut self.marks {
            let of_group = |(session, agent): &Subject| {
                group.sessions.contains(session) || group.agents.contains(agent)
            };
            marks.fresh.retain(|subject| !of_group(subject));
            marks.decided.retain(|subject| !of_group(subject));
            marks.lacking.retain(|fact, subjects| {
                subjects.retain(|subject| !of_group(subject));
                let gone = match fact {
                    Lacked::Run(run) => group.runs.contains(run),
                    Lacked::Agent(agent) => group.agents.contains(agent),
                    Lacked::Session(session) => group.sessions.contains(session),
                };
                !gone && !subjects.is_empty()
            });
        }
    }

    /// Counts again the subjects decided twice: a session that folded left its subjects in the
    /// count, and it comes back for the event without the earlier text, which no longer counts.
    /// Then it takes the start of an agent or of a session in place, where every text of the id
    /// starts the same one and the ledger took no other start of it ([`Ledger::starts_again`]),
    /// and leaves any other event to [`Projection::replace`].
    fn takes_again(&mut self, stored: &Stored, before: &Before) -> bool {
        let came_back = |session: &SessionId| {
            let mut places = before.places().into_iter().flatten();
            places.any(|(_, place)| place.as_ref() == Some(session))
        };
        let (starts, decisions) = (&self.starts, &self.decisions);
        self.twice.retain(|(session, agent)| {
            let held = decisions.get(session);
            let folded = held.is_none() && !starts.contains_key(session) && !came_back(session);
            folded || (held.and_then(|of| of.get(agent))).is_some_and(|of| shadow(of) > 1)
        });
        before.same_kind() && before.same_tree() && self.starts_again(stored)
    }

    /// Forgets the group as at a fold, with the agents that started in its runs and the subjects of
    /// it that were decided twice, since its decisions come again. It says `false` where the events
    /// of the group do not give all of that again (the module doc). What a writer has not taken yet
    /// of an agent of the group in a session outside it stays, as nothing gives it again, and a
    /// worker that started outside the group and waits in a session of it is fresh for a writer: its
    /// start does not come again, and its decision and what it was found in may have changed.
    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        let mut group = group.clone();
        for (agent, starts) in &self.started {
            if starts.iter().any(|(run, _)| group.runs.contains(run)) {
                group.agents.insert(*agent);
            }
        }
        if !self.comes_again_with(&group) {
            return false;
        }
        let stays = |(session, agent): &Subject| {
            !group.sessions.contains(session) && group.agents.contains(agent)
        };
        let (mut fresh, mut decided) = (Vec::new(), Vec::new());
        if let Some(marks) = &self.marks {
            let lacking = marks.lacking.values().flatten();
            fresh.extend((marks.fresh.iter().chain(lacking)).copied().filter(stays));
            decided.extend(marks.decided.iter().copied().filter(stays));
        }
        self.forget(&group);
        let waiting = (group.sessions.iter())
            .filter_map(|session| self.undecided.get_key_value(session))
            .flat_map(|(session, agents)| agents.iter().map(|agent| (*session, *agent)));
        fresh.extend(waiting);
        if let Some(marks) = &mut self.marks {
            marks.fresh.extend(fresh);
            marks.decided.extend(decided);
        }
        (self.twice).retain(|(session, _)| !group.sessions.contains(session));
        true
    }

    /// Whether it holds the start of a run, the start of an agent, or the start or a decision of a
    /// session. It keeps nothing by a harness id.
    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => self.runs.contains_key(run),
            Key::Agent(agent) => self.agents.contains_key(agent),
            Key::Session(session) => {
                self.starts.contains_key(session) || self.decisions.contains_key(session)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod again;

#[cfg(test)]
mod folded;

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use hive_core::event::placement::Level;
    use hive_core::id::ReportedName;
    use hive_core::placement::Tier;
    use hive_core::spine::AgentRole;
    use hive_store::contract::suite::check_order_of_arrival;
    use hive_store::contract::{
        MemoryStore, Projection, Reader, Reads, Scope, Store, Stored, Writer, catch_up, rebuild,
    };
    use hive_store::log::follow::Followers;

    use hive_core::id::{AgentId, SessionId};
    use hive_core::time::Timestamp;

    use super::Ledger;
    use crate::shadow::world::{
        agent_id, agent_started, decided, event_id, harness, ledger_of, node_id, project_id, role,
        run_id, run_started, session_id, session_resumed, session_started, store, store_of, time,
        worker_decided, worker_of, worker_started, workspace_id,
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

    /// The decision of a subject is its first, by the time of the event and then by the text of its
    /// id, as the route of the router names it, and only two decisions in shadow are a fault.
    #[test]
    fn the_first_decision_of_a_subject_is_the_earliest_then_the_least_id() {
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
            .decided((session_id(1), agent_id(1)))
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
            ledger
                .decided((session_id(2), agent_id(1)))
                .map(|(id, _)| id),
            Some(event_id(33)),
            "a decision of any level stands: {LEDGER}"
        );
        assert_eq!(
            ledger.twice(),
            1,
            "a decision at enforce beside one in shadow is no fault: {LEDGER}"
        );
        assert_eq!(ledger.decided((session_id(3), agent_id(1))), None);
        assert_eq!(
            ledger.decision(session_id(1)),
            None,
            "a session whose start the ledger did not take has no decision of its own: {LEDGER}"
        );
    }

    /// A worker hosted in a session is a subject of its own: it waits for its start, the start of
    /// its run and the start of the session that hosts it, in any order, and its decision stands
    /// beside the session's and never as it, the first of its own by the time and then the id.
    #[test]
    fn a_worker_hosted_in_a_session_is_a_subject_of_its_own() {
        let worker = worker_of(1, "worker-1");
        let started = [
            run_started(1, 0, 1, 1),
            agent_started(2, 0, 1, 1, None),
            session_started(3, 2, (1, 1, 1), "cli", 1),
            worker_started(4, (1, 1, 1), "worker-1", "Explore"),
        ];
        let pending = |log: &[String]| -> Vec<(SessionId, AgentId, Timestamp)> {
            ledger_of(log)
                .pending()
                .iter()
                .map(|facts| (facts.session, facts.agent, facts.started_at))
                .collect()
        };
        assert_eq!(
            pending(&started[1..]),
            [],
            "neither waits without the start of their run: {LEDGER}"
        );
        let without_host = [started[0].clone(), started[1].clone(), started[3].clone()];
        assert_eq!(
            pending(&without_host),
            [],
            "a worker waits for the start of the session that hosts it: {LEDGER}"
        );
        let ledger = ledger_of(&started);
        let facts = ledger
            .worker_facts(worker)
            .expect("the worker's facts are known");
        assert_eq!(
            (facts.session, facts.run, facts.project, facts.started_at),
            (session_id(1), run_id(1), project_id(1), time(4)),
            "a worker is decided in the session that hosts it, at its own start: {LEDGER}"
        );
        assert_eq!(facts.role, Some(reported("Explore")));
        assert_eq!(facts.found.harness(), &harness("cli"));
        assert_eq!(
            pending(&started),
            [
                (session_id(1), agent_id(1), time(2)),
                (session_id(1), worker, time(4))
            ]
        );

        let mut log = started.to_vec();
        log.extend([
            decided(20, 2, (1, 1, 1), Level::Shadow, Tier::Standard),
            worker_decided(22, 4, (1, 1), "worker-1", Tier::Fast),
            worker_decided(21, 4, (1, 1), "worker-1", Tier::Bulk),
        ]);
        check_order_of_arrival(store, Ledger::default, Ledger::clone, &log);
        let ledger = ledger_of(&log);
        assert_eq!(ledger.pending(), [], "both are decided: {LEDGER}");
        assert_eq!(
            ledger.decision(session_id(1)).map(|(id, _)| id),
            Some(event_id(20)),
            "the session's own decision is that of the agent of its start: {LEDGER}"
        );
        let workers: Vec<_> = ledger
            .workers(session_id(1))
            .iter()
            .map(|(agent, id, decided)| (*agent, *id, decided.placement.tier))
            .collect();
        assert_eq!(
            workers,
            [(worker, event_id(21), Tier::Bulk)],
            "the worker's first decision, the least id of two at one time: {LEDGER}"
        );
        assert_eq!(
            ledger.twice(),
            1,
            "the worker is decided twice in shadow, and the session once: {LEDGER}"
        );

        let mut early = started.to_vec();
        early.extend([
            worker_decided(21, 4, (1, 1), "worker-1", Tier::Bulk),
            decided(20, 5, (1, 1, 1), Level::Shadow, Tier::Standard),
        ]);
        let ledger = ledger_of(&early);
        assert_eq!(
            ledger.decision(session_id(1)).map(|(id, _)| id),
            Some(event_id(20)),
            "a worker decided before the session's own agent leaves the decision of the session to that agent, and never gives it the worker's: {LEDGER}"
        );
        assert_eq!(
            ledger
                .workers(session_id(1))
                .iter()
                .map(|(agent, id, _)| (*agent, *id))
                .collect::<Vec<_>>(),
            [(worker, event_id(21))],
            "the earlier decision is the worker's alone: {LEDGER}"
        );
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

    /// The text of an event as it comes again from Hive, in place of the one that came from a
    /// hook: the source of Hive comes first, so the store holds it over the hook's.
    fn from_hive(text: &str) -> String {
        assert!(text.contains(r#""source":"hook""#), "a text of a hook");
        text.replacen(r#""source":"hook""#, r#""source":"hive""#, 1)
    }

    /// The start of the session 5 of [`unread_start`] in a later version still, which this build
    /// keeps unread and the store holds over the earlier.
    fn unread_start_later() -> String {
        unread_start().replacen(r#""version":2"#, r#""version":3"#, 1)
    }

    /// The starts of the run 1, its agent 1 and its session 1, which the ledger takes.
    fn started() -> Vec<String> {
        vec![
            run_started(1, 0, 1, 1),
            agent_started(2, 1, 1, 1, None),
            session_started(3, 2, (1, 1, 1), "cli", 1),
        ]
    }

    /// The events whose facts the ledger never takes: a resume, of a kind it does not read, and a
    /// start that this build cannot read, beside an event of a kind it does not read whose id a
    /// start of the session 6 takes later.
    fn untaken() -> Vec<String> {
        vec![
            session_resumed(20, 5, (1, 1, 1)),
            unread_start(),
            session_resumed(21, 6, (1, 1, 6)),
        ]
    }

    /// Each event of [`untaken`] as it comes again: the resume from Hive, the start in a later
    /// version, and a start of the session 6 from Hive, of a kind the ledger reads.
    fn again() -> Vec<String> {
        vec![
            from_hive(&session_resumed(20, 5, (1, 1, 1))),
            unread_start_later(),
            from_hive(&session_started(21, 6, (1, 1, 6), "cli", 1)),
        ]
    }

    /// The ledger of a store that holds the texts, the position it reached, and the events that
    /// come again after it once the store took `then`.
    fn came_again(first: &[String], then: &[String]) -> (Ledger, MemoryStore, Vec<Stored>) {
        let mut store = store_of(first);
        let mut ledger = Ledger::new();
        let at = rebuild(&mut ledger, &store.reader()).expect("the store in memory reads");
        store
            .append(then.to_vec())
            .expect("the store in memory appends");
        let page = store
            .reader()
            .read(&Scope::All, at.as_ref(), NonZeroUsize::MAX)
            .expect("the store in memory reads");
        let came = page
            .entries
            .iter()
            .filter_map(|entry| entry.event())
            .filter(|event| event.again)
            .cloned()
            .collect();
        (ledger, store, came)
    }

    /// The ledger built once from what a store holds.
    fn built_once(store: &MemoryStore) -> Ledger {
        let mut ledger = Ledger::new();
        rebuild(&mut ledger, &store.reader()).expect("the store in memory reads");
        ledger
    }

    /// An event that comes again in place of one whose facts the ledger did not take is taken in
    /// place, applied where the ledger reads its kind and left where it does not or where this
    /// build cannot read it, and the ledger is the one built once from the log.
    #[test]
    fn an_event_that_comes_again_where_the_ledger_took_no_facts_is_taken_in_place() {
        let first: Vec<_> = started().into_iter().chain(untaken()).collect();
        for (index, then) in again().into_iter().enumerate() {
            let (mut ledger, store, came) = came_again(&first, &[then]);
            assert_eq!(came.len(), 1, "the event {index} comes again");
            assert!(ledger.replace(&came[0]), "the event {index}: {LEDGER}");
            assert_eq!(
                ledger,
                built_once(&store),
                "the event {index}, taken in place: {LEDGER}"
            );
        }
        let (mut ledger, store, came) = came_again(&first, &again());
        assert_eq!(came.len(), 3, "every event comes again");
        assert_eq!(ledger.start(session_id(6)), None);
        for event in &came {
            assert!(ledger.replace(event), "{LEDGER}");
        }
        assert_eq!(ledger, built_once(&store), "{LEDGER}");
        assert_eq!(
            ledger.start(session_id(6)).map(|start| start.at),
            Some(time(6)),
            "a start that comes again in place of a resume is applied: {LEDGER}"
        );
    }

    /// An event that comes again in place of one whose facts the ledger took is left to a
    /// rebuild, of a kind it reads or not, and `catch_up` gives the ledger built once.
    #[test]
    fn an_event_that_comes_again_where_the_ledger_took_facts_is_left_to_a_rebuild() {
        for then in [
            from_hive(&session_started(3, 2, (1, 1, 1), "other", 2)),
            from_hive(&session_resumed(3, 2, (1, 1, 1))),
        ] {
            let (mut ledger, store, came) = came_again(&started(), &[then]);
            assert_eq!(came.len(), 1, "the event comes again");
            assert!(!ledger.replace(&came[0]), "{LEDGER}");
            let at = rebuild(&mut ledger, &store_of(&started()).reader())
                .expect("the store in memory reads");
            catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store in memory reads");
            assert_eq!(ledger, built_once(&store), "{LEDGER}");
        }
    }

    /// The ledger as the followers of the daemon keep it, with the number of its resets: each a
    /// rebuild from the beginning. A reset keeps the number.
    #[derive(Debug, Default)]
    struct Counted {
        ledger: Ledger,
        resets: usize,
    }

    impl PartialEq for Counted {
        fn eq(&self, other: &Self) -> bool {
            self.ledger == other.ledger
        }
    }

    impl Projection for Counted {
        fn name(&self) -> &'static str {
            self.ledger.name()
        }

        fn version(&self) -> u32 {
            self.ledger.version()
        }

        fn reads(&self) -> Reads {
            self.ledger.reads()
        }

        fn apply(&mut self, event: &Stored) {
            self.ledger.apply(event);
        }

        fn replace(&mut self, event: &Stored) -> bool {
            self.ledger.replace(event)
        }

        fn reset(&mut self) {
            self.resets += 1;
            self.ledger.reset();
        }
    }

    /// Through the followers of the daemon, events that come again where the ledger took no facts
    /// rebuild nothing, and one that comes again where it took facts rebuilds it once, alone;
    /// either way the ledger is the one built once from the log.
    #[test]
    fn the_followers_rebuild_the_ledger_only_where_an_event_comes_again_in_place_of_its_facts() {
        let first: Vec<_> = started().into_iter().chain(untaken()).collect();
        let mut store = store_of(&first);
        let mut followers = Followers::new();
        followers
            .add(Counted::default())
            .expect("the ledger is added once");
        followers
            .catch_up(&store.reader())
            .expect("the store in memory reads");
        let counted = |followers: &Followers| {
            let counted = followers.get::<Counted>().expect("the ledger is followed");
            (counted.ledger.clone(), counted.resets)
        };
        let (_, rebuilt) = counted(&followers);

        store.append(again()).expect("the store in memory appends");
        followers
            .catch_up(&store.reader())
            .expect("the store in memory reads");
        let (ledger, resets) = counted(&followers);
        assert_eq!(
            resets, rebuilt,
            "an event that comes again where the ledger took no facts rebuilds nothing: {LEDGER}"
        );
        assert_eq!(ledger, built_once(&store), "{LEDGER}");

        let start = from_hive(&session_started(3, 2, (1, 1, 1), "other", 2));
        store
            .append(vec![start])
            .expect("the store in memory appends");
        followers
            .catch_up(&store.reader())
            .expect("the store in memory reads");
        let (ledger, resets) = counted(&followers);
        assert_eq!(
            resets,
            rebuilt + 1,
            "an event that comes again where the ledger took facts rebuilds it once: {LEDGER}"
        );
        assert_eq!(ledger, built_once(&store), "{LEDGER}");
    }

    /// The count of the subjects decided twice in shadow, made again from every decision that
    /// the ledger holds.
    fn counted(ledger: &Ledger) -> u64 {
        let twice = ledger
            .decisions
            .values()
            .flat_map(std::collections::BTreeMap::values)
            .filter(|points| {
                points
                    .values()
                    .filter(|decided| decided.level == Level::Shadow)
                    .count()
                    > 1
            })
            .count();
        u64::try_from(twice).expect("a count")
    }

    /// The ledger keeps the count of the subjects decided twice in shadow as it takes each
    /// decision: after every event, in the order of the log and in the order turned round, it is
    /// the count made again from every decision, a third decision of a subject adds nothing, and
    /// a decision at `enforce` beside one in shadow is no fault until a second in shadow comes.
    #[test]
    fn the_ledger_keeps_the_count_of_the_subjects_decided_twice_as_it_takes_each_decision() {
        let mut log = log();
        log.push(decided(15, 3, (1, 1, 1), Level::Shadow, Tier::Standard));
        log.push(decided(16, 3, (2, 2, 2), Level::Shadow, Tier::Fast));
        for order in [log.clone(), log.iter().rev().cloned().collect()] {
            for taken in 1..=order.len() {
                let ledger = ledger_of(&order[..taken]);
                assert_eq!(
                    ledger.twice(),
                    counted(&ledger),
                    "after {taken} events: {LEDGER}"
                );
            }
        }
        assert_eq!(ledger_of(&log).twice(), 1, "{LEDGER}");
        log.push(decided(17, 4, (2, 2, 2), Level::Shadow, Tier::Deep));
        assert_eq!(ledger_of(&log).twice(), 2, "{LEDGER}");
    }

    /// The run 1 with its agent 1, and the sessions 1 to `sessions` of that agent, which wait.
    fn waiting(sessions: u8) -> Vec<String> {
        let mut log = vec![run_started(1, 0, 1, 1), agent_started(2, 0, 1, 1, None)];
        log.extend((1..=sessions).map(|session| {
            session_started(session.saturating_add(2), 10, (1, 1, session), "cli", 1)
        }));
        log
    }

    /// A writer takes from the ledger only what came since it last took (the module doc, What a
    /// writer has not taken yet): with 8 or 200 sessions that wait from before, one session more
    /// gives one, and a take with nothing new gives nothing. A decision is given as decided, a
    /// session whose run has not started is kept back until the run's start comes, and a rebuild
    /// gives every session that waits again.
    #[test]
    fn a_writer_takes_only_what_came_since_it_last_took_however_many_wait_from_before() {
        let sessions = |fresh: &super::Fresh| -> Vec<SessionId> {
            fresh.pending.iter().map(|facts| facts.session).collect()
        };
        for before in [8_u8, 200] {
            let mut store = store_of(&waiting(before));
            let mut ledger = Ledger::new();
            let at = catch_up(&mut ledger, &store.reader(), None).expect("the store reads");
            let first = ledger.take_fresh();
            assert!(first.first, "{LEDGER}");
            assert_eq!(first.pending.len(), usize::from(before), "{LEDGER}");
            assert_eq!(ledger.take_fresh().pending, [], "nothing came: {LEDGER}");

            let next = before.saturating_add(1);
            store
                .append(vec![session_started(
                    next.saturating_add(2),
                    20,
                    (1, 1, next),
                    "cli",
                    1,
                )])
                .expect("the store appends");
            let at = catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
            let fresh = ledger.take_fresh();
            assert_eq!(
                (sessions(&fresh), fresh.first),
                (vec![session_id(next)], false),
                "one session more gives one, with {before} that wait from before: {LEDGER}"
            );

            store
                .append(vec![
                    decided(250, 21, (1, 1, 1), Level::Shadow, Tier::Fast),
                    agent_started(251, 22, 2, 2, None),
                    session_started(252, 23, (2, 2, 255), "cli", 1),
                ])
                .expect("the store appends");
            let at = catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
            let fresh = ledger.take_fresh();
            assert_eq!(
                (sessions(&fresh), fresh.decided),
                (Vec::new(), vec![(session_id(1), agent_id(1))]),
                "a decision is given, and a session whose run has not started is kept back: {LEDGER}"
            );
            store
                .append(vec![run_started(253, 24, 2, 1)])
                .expect("the store appends");
            catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
            assert_eq!(
                sessions(&ledger.take_fresh()),
                [session_id(255)],
                "the run's start came: {LEDGER}"
            );

            rebuild(&mut ledger, &store.reader()).expect("the store reads");
            let again = ledger.take_fresh();
            assert_eq!(
                (again.pending.len(), again.first),
                (usize::from(before).saturating_add(1), false),
                "a rebuild gives every session that waits again, and not the one decided: {LEDGER}"
            );
        }
    }

    /// A subject whose facts come after its own start is kept back under the start that it lacks,
    /// and comes in the take after that start: a worker hosted in a session whose start comes
    /// after the worker's, and a session whose agent starts after it (the module doc, What a writer
    /// has not taken yet).
    #[test]
    fn a_subject_is_kept_back_until_the_start_that_it_lacks_comes() {
        let subjects = |fresh: &super::Fresh| -> Vec<(SessionId, AgentId)> {
            fresh
                .pending
                .iter()
                .map(|facts| (facts.session, facts.agent))
                .collect()
        };
        let mut store = store_of(&[run_started(1, 0, 1, 1), agent_started(2, 0, 1, 1, None)]);
        let mut ledger = Ledger::new();
        let at = catch_up(&mut ledger, &store.reader(), None).expect("the store reads");
        assert_eq!(ledger.take_fresh().pending, [], "{LEDGER}");
        store
            .append(vec![worker_started(11, (1, 1, 1), "worker-1", "Explore")])
            .expect("the store appends");
        let at = catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
        assert_eq!(
            ledger.take_fresh().pending,
            [],
            "the worker waits for the session that hosts it: {LEDGER}"
        );
        store
            .append(vec![session_started(3, 10, (1, 1, 1), "cli", 1)])
            .expect("the store appends");
        catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
        assert_eq!(
            subjects(&ledger.take_fresh()),
            [
                (session_id(1), agent_id(1)),
                (session_id(1), worker_of(1, "worker-1"))
            ],
            "the start of the host gives the session and its worker: {LEDGER}"
        );

        let mut store = store_of(&[run_started(1, 0, 1, 1)]);
        let mut ledger = Ledger::new();
        let at = catch_up(&mut ledger, &store.reader(), None).expect("the store reads");
        assert_eq!(ledger.take_fresh().pending, [], "{LEDGER}");
        store
            .append(vec![session_started(3, 10, (1, 1, 1), "cli", 1)])
            .expect("the store appends");
        let at = catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
        assert_eq!(
            ledger.take_fresh().pending,
            [],
            "the session waits for the start of its agent: {LEDGER}"
        );
        store
            .append(vec![agent_started(2, 0, 1, 1, None)])
            .expect("the store appends");
        catch_up(&mut ledger, &store.reader(), at.as_ref()).expect("the store reads");
        assert_eq!(
            subjects(&ledger.take_fresh()),
            [(session_id(1), agent_id(1))],
            "the start of its agent gives the session: {LEDGER}"
        );
        assert_eq!(
            ledger,
            built_once(&store),
            "what a writer took is no part of what the ledger answers: {LEDGER}"
        );
    }
}
