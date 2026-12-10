//! The ingest: the one way an event reaches the log.
//!
//! Whatever observed a session, a hook, the status line, telemetry or an importer, hands its
//! events here, and the ingest appends them as one batch through the one writer of the store. The
//! walking skeleton does two things. Block B09 adds the rest: the check at the door, the
//! normalising, the attribution of a session to a project, and the states.
//!
//! 1. **It opens a run around a session that was started by hand.** The start of a session that
//!    states the id its harness gave it, in a run that neither the tree nor the batch starts, is
//!    such a session. Before that start the ingest writes `run.started` and `agent.started`, both
//!    from the source `hive`, at the time of the session's start: the run with the shape
//!    `one_agent`, the trigger `person`, the person of the home as its actor and its owner, in the
//!    project that the home keeps for a folder that no project declares, under a name that it
//!    claims first; the agent as the root of the run, in a session of its own, with no role. An
//!    adapter writes neither, since it knows no project, person or name of a run, and so a session
//!    that only an importer saw has its run as well.
//! 2. **It keeps one agent to an address.** The name of an agent is its address within its run,
//!    so no two agents of a run hold one name (`hive_core::spine::check_agents`). A harness that
//!    names a worker by its type names two workers of one type alike, so an `agent.started` whose
//!    name another agent of its run holds, in the tree or earlier in the batch, takes the first
//!    free name of the form `<name>-<n>` from 2 on, as the spine's `developer-2`: the second
//!    `explore` is `explore-2`. A name that the agent itself holds is free for it, so a start
//!    that comes again takes the name that it took the first time. Where `<name>-<n>` would pass
//!    the longest name, the name is cut to make room for `-<n>`.
//! 3. **It appends.** Each event is written as `hive-core` serialises it, and the batch is
//!    appended whole or not at all: where an event that the ingest composes cannot be made, it
//!    appends nothing.
//!
//! The ingest writes each start once: it asks the tree, which is rebuilt from the log, and the
//! batch it is composing. So a second start of the same session, from another source or after a
//! restart, opens nothing.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source, agent, run};
use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId};
use hive_core::name::{AgentName, MAX_LEN, RunName};
use hive_core::spine::{Hosting, Shape, Trigger};

use crate::contract::{Appended, Claim, StoreError, Writer};
use crate::projections::tree::Tree;

/// The name of the root agent of a run that the ingest opens.
pub const ROOT: &str = "coordinator";

/// What the home states of itself, which no event of a harness says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Home {
    /// The node of the home.
    pub node: NodeId,
    /// The person of the home.
    pub person: PersonId,
    /// The project that the home keeps for a folder that no project declares.
    pub unfiled: ProjectId,
}

/// Why a batch was not taken. Nothing of it was appended.
#[derive(Debug)]
pub enum NotTaken {
    /// The store cannot be written.
    Store(StoreError),
    /// The system gave no randomness for a made id.
    NoEntropy(NoEntropy),
    /// An event that the ingest composed breaks a rule of its kind.
    Event(EventError),
    /// Other runs of the project hold every name that the ingest gives the run it opens.
    NoName(RunId),
}

/// The ingest of one home.
#[derive(Clone, Copy, Debug)]
pub struct Ingest {
    home: Home,
}

impl Ingest {
    /// The ingest of this home.
    pub fn new(home: Home) -> Self {
        Self { home }
    }

    /// The home that it writes for.
    pub fn home(&self) -> Home {
        self.home
    }

    /// Takes the events of one observation: opens a run around each session started by hand that
    /// neither the tree nor the batch starts, gives each agent that starts a name that no other
    /// agent of its run holds, and appends everything as one batch. It gives what became of each
    /// text, in the order of the batch: the starts that it opened come right before the start of
    /// their session.
    pub fn take<W: Writer>(
        &self,
        events: Vec<Event>,
        tree: &Tree,
        writer: &mut W,
        clock: &dyn Clock,
        entropy: &dyn Entropy,
    ) -> Result<Vec<Appended>, NotTaken> {
        // The runs that the batch starts itself, and then the runs that it opens.
        let mut started: BTreeSet<RunId> = events
            .iter()
            .filter(|event| matches!(event.data, Data::RunStarted(_)))
            .filter_map(|event| event.run)
            .collect();
        let mut names = Names::new(tree);
        let mut batch = Vec::with_capacity(events.len() + 2);
        for event in events {
            if let (Data::SessionStarted(start), Some(run)) = (&event.data, event.run)
                && let Some(harness_id) = &start.harness_id
                && tree.run(run).is_none()
                && started.insert(run)
            {
                for opened in self.open(&event, run, harness_id, writer, clock, entropy)? {
                    batch.push(text_of(&names.give(opened)?));
                }
            }
            batch.push(text_of(&names.give(event)?));
        }
        writer.append(batch).map_err(NotTaken::Store)
    }

    /// The start of the run and of its root agent around a session started by hand.
    fn open<W: Writer>(
        &self,
        session: &EventFields,
        run: RunId,
        harness_id: &ExternalId,
        writer: &mut W,
        clock: &dyn Clock,
        entropy: &dyn Entropy,
    ) -> Result<[Event; 2], NotTaken> {
        let name = self.name(run, harness_id, writer)?;
        let id = || -> Result<EventId, NotTaken> {
            Ok(draw(clock, entropy)
                .map_err(NotTaken::NoEntropy)?
                .id(EventId::new))
        };
        let envelope = |id: EventId, data: Data| EventFields {
            id,
            at: session.at,
            node: self.home.node,
            source: Source::Hive,
            run: Some(run),
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data,
        };
        let run_started = run::Started {
            project: self.home.unfiled,
            name,
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: self.home.person,
        };
        // Hive made the agent up, and no harness names it: its start has a made id.
        let agent_started = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: root(),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let run_event = Event::new(EventFields {
            actor: Some(Actor::Person {
                person: self.home.person,
            }),
            ..envelope(id()?, run_started.into())
        })
        .map_err(NotTaken::Event)?;
        let agent_event = Event::new(EventFields {
            agent: session.agent,
            ..envelope(id()?, agent_started.into())
        })
        .map_err(NotTaken::Event)?;
        Ok([run_event, agent_event])
    }

    /// The name of a run that the ingest opens, claimed for it: `session-` and the first eight
    /// letters and digits of the id that the harness gave the session, in lower case, or where
    /// another run of the project holds that name, the same with `-` and the first eight digits of
    /// the run's own id.
    fn name<W: Writer>(
        &self,
        run: RunId,
        harness_id: &ExternalId,
        writer: &mut W,
    ) -> Result<RunName, NotTaken> {
        let short: String = harness_id
            .as_str()
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .take(8)
            .collect();
        let own: String = run
            .to_string()
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(8)
            .collect();
        for text in [format!("session-{short}"), format!("session-{short}-{own}")] {
            let Ok(name) = text.parse::<RunName>() else {
                continue;
            };
            let claim = writer
                .claim(self.home.unfiled, &name, run)
                .map_err(NotTaken::Store)?;
            if claim == Claim::Held {
                return Ok(name);
            }
        }
        Err(NotTaken::NoName(run))
    }
}

/// The names that the agents of each run hold: those of the tree, and those that the batch gives.
struct Names<'t> {
    tree: &'t Tree,
    /// The holder of each name of each run that the batch has asked about, the tree's first.
    held: BTreeMap<RunId, BTreeMap<AgentName, AgentId>>,
}

impl<'t> Names<'t> {
    fn new(tree: &'t Tree) -> Self {
        Self {
            tree,
            held: BTreeMap::new(),
        }
    }

    /// The event with a name that no other agent of its run holds, where it starts an agent, and
    /// as it came otherwise.
    fn give(&mut self, event: Event) -> Result<Event, NotTaken> {
        let (Data::AgentStarted(data), Some(run), Some(agent)) =
            (&event.data, event.run, event.agent)
        else {
            return Ok(event);
        };
        let tree = self.tree;
        let held = self.held.entry(run).or_insert_with(|| {
            tree.agents(run)
                .iter()
                .map(|node| (node.agent.name.clone(), node.agent.id))
                .collect()
        });
        let free = |name: &AgentName| held.get(name).is_none_or(|holder| *holder == agent);
        if free(&data.name) {
            held.insert(data.name.clone(), agent);
            return Ok(event);
        }
        // Of `held.len() + 1` names, one is free: the run holds `held.len()` names.
        let name = (2..held.len() + 3)
            .filter_map(|n| numbered(&data.name, n))
            .find(free)
            .unwrap_or_else(|| unreachable!("one of more names than the run holds is free"));
        held.insert(name.clone(), agent);
        let data = agent::Started {
            name,
            ..data.clone()
        };
        Event::new(EventFields {
            data: data.into(),
            ..event.into_fields()
        })
        .map_err(NotTaken::Event)
    }
}

/// `<name>-<n>`, with the name cut where the whole would pass the longest name.
fn numbered(name: &AgentName, n: usize) -> Option<AgentName> {
    let suffix = format!("-{n}");
    let keep = MAX_LEN.checked_sub(suffix.len())?;
    let base: String = name.as_str().chars().take(keep).collect();
    format!("{base}{suffix}").parse().ok()
}

/// The name of the root agent, [`ROOT`].
fn root() -> AgentName {
    ROOT.parse()
        .unwrap_or_else(|_| unreachable!("{ROOT} is a name"))
}

/// The text of an event, as `hive-core` serialises it. Every event serialises: its fields are
/// text, numbers and maps keyed by text. A text that came out empty would be refused by the store
/// and counted, as every text that is no event is.
fn text_of(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::event::{EventKey, KindName, ReadEvent, session};
    use hive_core::id::{AgentId, SessionId, WorkspaceId};
    use hive_core::name::HarnessName;
    use hive_core::spine::Hosting;
    use hive_core::time::{Duration, Timestamp};

    use super::*;
    use crate::contract::{
        Entry, MemoryStore, Reader, Scope, Store, StoreId, Stored, catch_up, rebuild,
    };

    /// Where a failure of the ingest is mended.
    const INGEST: &str = "Ingest::take in crates/hive-store/src/ingest/mod.rs";

    /// A home, its store, and the tree that follows the store, as the daemon holds them.
    struct Daemon {
        home: Home,
        ingest: Ingest,
        store: MemoryStore,
        tree: Tree,
        reached: Option<crate::contract::Position>,
        clock: SimulatedClock,
        entropy: SeededEntropy,
    }

    impl Daemon {
        fn new() -> Self {
            let clock = SimulatedClock::new(time(0));
            let entropy = SeededEntropy::new(7);
            let made = || draw(&clock, &entropy).expect("seeded entropy draws");
            let home = Home {
                node: made().id(NodeId::new),
                person: made().id(PersonId::new),
                unfiled: made().id(ProjectId::new),
            };
            let store = MemoryStore::new(StoreId::new(made()));
            Self {
                home,
                ingest: Ingest::new(home),
                store,
                tree: Tree::default(),
                reached: None,
                clock,
                entropy,
            }
        }

        /// Takes a batch and catches the tree up, as the daemon does before it answers a hook.
        fn take(&mut self, events: Vec<Event>) -> Vec<Appended> {
            let appended = self
                .ingest
                .take(
                    events,
                    &self.tree,
                    &mut self.store,
                    &self.clock,
                    &self.entropy,
                )
                .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"));
            self.reached = catch_up(&mut self.tree, &self.store.reader(), self.reached.as_ref())
                .expect("the store in memory reads");
            appended
        }

        /// The start of a session by hand, as an adapter writes it, at a second after the start of
        /// the test.
        fn started(&self, harness_id: &str, second: u64) -> Event {
            let harness: HarnessName = "claude-code".parse().expect("a name");
            let harness_id = ExternalId::from_reported(harness_id).expect("an id");
            let session = SessionId::derived(&harness, None, &harness_id);
            Event::new(EventFields {
                id: EventId::derived(&EventKey {
                    session,
                    kind: KindName::of::<session::Started>(),
                    harness_id: harness_id.clone(),
                }),
                at: time(second),
                node: self.home.node,
                source: Source::Hook,
                run: Some(RunId::derived(session)),
                agent: Some(AgentId::derived(session)),
                session: Some(session),
                turn: None,
                actor: None,
                data: session::Started {
                    harness,
                    workspace: WorkspaceId::derived(self.home.node, "/work/shop"),
                    harness_id: Some(harness_id),
                }
                .into(),
            })
            .expect("the start of a session keeps the rules of its kind")
        }

        /// Every event that the store holds, in the order of the log.
        fn held(&self) -> Vec<Stored> {
            let reader = self.store.reader();
            let page = reader
                .read(&Scope::All, None, core::num::NonZeroUsize::MAX)
                .expect("the store in memory reads");
            page.entries
                .into_iter()
                .filter_map(|entry| match entry {
                    Entry::Event(stored) => Some(*stored),
                    Entry::Left { .. } => None,
                })
                .collect()
        }
    }

    fn time(second: u64) -> Timestamp {
        let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let since = Duration::from_millis(second * 1000).expect("a duration");
        start.checked_add(since).expect("a time")
    }

    /// The event of a stored text.
    fn event(stored: &Stored) -> &Event {
        match &stored.event {
            ReadEvent::Read(event) => event,
            ReadEvent::Unread(unread) => {
                panic!("the store keeps unread an event that the ingest wrote: {unread:?}")
            }
        }
    }

    /// The kinds of the events, by their names.
    fn kinds(held: &[Stored]) -> Vec<&'static str> {
        held.iter()
            .map(|stored| event(stored).data.name())
            .collect()
    }

    #[test]
    fn a_session_by_hand_opens_its_run_and_its_root_agent_before_its_start() {
        let mut daemon = Daemon::new();
        let start = daemon.started("Coordinator-0042", 5);
        let (run, agent, session) = (start.run, start.agent, start.session);
        daemon.take(vec![start.clone()]);
        let held = daemon.held();
        assert_eq!(
            kinds(&held),
            ["run.started", "agent.started", "session.started"],
            "a session by hand is preceded in the batch by the start of its run and of its root agent: {INGEST}"
        );
        let (opened_run, opened_agent) = (event(&held[0]), event(&held[1]));
        for opened in [opened_run, opened_agent] {
            assert_eq!(
                opened.source,
                Source::Hive,
                "the ingest writes from the source hive"
            );
            assert_eq!(opened.at, start.at, "at the time of the session's start");
            assert_eq!(opened.node, daemon.home.node, "on the node of the home");
            assert_eq!(opened.run, run, "in the run of the session");
        }
        let Data::RunStarted(data) = &opened_run.data else {
            unreachable!("the kinds were checked")
        };
        assert_eq!(
            *data,
            run::Started {
                project: daemon.home.unfiled,
                name: "session-coordina".parse().expect("a name"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: daemon.home.person,
            }
        );
        assert_eq!(
            opened_run.actor,
            Some(Actor::Person {
                person: daemon.home.person
            })
        );
        let Data::AgentStarted(data) = &opened_agent.data else {
            unreachable!("the kinds were checked")
        };
        assert_eq!(opened_agent.agent, agent, "the agent of the session");
        assert_eq!(opened_agent.actor, None);
        assert_eq!(
            *data,
            agent::Started {
                parent: None,
                step: None,
                template: None,
                name: ROOT.parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            }
        );
        let run = run.expect("a run");
        let tree = &daemon.tree;
        assert_eq!(
            tree.run(run).map(|run| run.name.as_str()),
            Some("session-coordina")
        );
        let agents: Vec<AgentId> = tree.agents(run).iter().map(|node| node.agent.id).collect();
        assert_eq!(agents, [agent.expect("an agent")]);
        let sessions: Vec<SessionId> = tree
            .sessions(agents[0])
            .iter()
            .map(|session| session.id)
            .collect();
        assert_eq!(sessions, [session.expect("a session")]);
    }

    #[test]
    fn a_second_start_of_the_session_opens_nothing() {
        let mut daemon = Daemon::new();
        let start = daemon.started("coordinator", 0);
        let both = daemon.take(vec![start.clone(), start.clone()]);
        assert_eq!(
            both.len(),
            4,
            "two starts of one session in one batch open its run once: {INGEST} asks the batch it composes"
        );
        let again = daemon.take(vec![start.clone()]);
        assert_eq!(
            again.len(),
            1,
            "a start of a session whose run the tree holds opens nothing: {INGEST} asks the tree"
        );
        let mut by_another = start.into_fields();
        by_another.source = Source::TranscriptImport;
        let by_another = Event::new(by_another).expect("the same start from another source");
        assert_eq!(daemon.take(vec![by_another]).len(), 1);
        let runs = kinds(&daemon.held())
            .iter()
            .filter(|kind| **kind == "run.started")
            .count();
        assert_eq!(runs, 1, "the log holds one start of the run");
    }

    #[test]
    fn a_start_after_a_rebuild_opens_nothing() {
        let mut daemon = Daemon::new();
        let start = daemon.started("coordinator", 0);
        daemon.take(vec![start.clone()]);
        // A daemon that starts again rebuilds its tree from the log.
        let mut rebuilt = Tree::default();
        daemon.reached =
            rebuild(&mut rebuilt, &daemon.store.reader()).expect("the store in memory reads");
        daemon.tree = rebuilt;
        assert_eq!(
            daemon.take(vec![start]).len(),
            1,
            "a start of a session whose run the rebuilt tree holds opens nothing: {INGEST} asks the tree"
        );
    }

    #[test]
    fn a_name_that_is_taken_gets_the_digits_of_the_run() {
        let mut daemon = Daemon::new();
        let other = draw(&daemon.clock, &daemon.entropy)
            .expect("seeded entropy draws")
            .id(RunId::new);
        let taken: RunName = "session-coordina".parse().expect("a name");
        assert_eq!(
            daemon
                .store
                .claim(daemon.home.unfiled, &taken, other)
                .expect("the store in memory claims"),
            Claim::Held
        );
        let start = daemon.started("coordinator", 0);
        let run = start.run.expect("a run");
        daemon.take(vec![start]);
        let own: String = run.to_string().chars().take(8).collect();
        assert_eq!(
            daemon.tree.run(run).map(|run| run.name.to_string()),
            Some(format!("session-coordina-{own}")),
            "where another run holds the name, the ingest appends the first eight digits of the run's id: Ingest::name in {INGEST}"
        );
        // Both names held: the ingest appends nothing.
        let mut crowded = Daemon::new();
        let start = crowded.started("coordinator", 0);
        let run = start.run.expect("a run");
        let own: String = run.to_string().chars().take(8).collect();
        for name in [
            "session-coordina".to_owned(),
            format!("session-coordina-{own}"),
        ] {
            let name: RunName = name.parse().expect("a name");
            crowded
                .store
                .claim(crowded.home.unfiled, &name, other)
                .expect("the store in memory claims");
        }
        let taken = crowded.ingest.take(
            vec![start],
            &crowded.tree,
            &mut crowded.store,
            &crowded.clock,
            &crowded.entropy,
        );
        assert!(matches!(taken, Err(NotTaken::NoName(named)) if named == run));
        assert!(crowded.held().is_empty());
    }

    #[test]
    fn a_session_that_states_no_harness_id_opens_nothing() {
        let mut daemon = Daemon::new();
        let mut start = daemon.started("coordinator", 0).into_fields();
        let session = draw(&daemon.clock, &daemon.entropy)
            .expect("seeded entropy draws")
            .id(SessionId::new);
        start.id = draw(&daemon.clock, &daemon.entropy)
            .expect("seeded entropy draws")
            .id(EventId::new);
        start.session = Some(session);
        if let Data::SessionStarted(data) = &mut start.data {
            data.harness_id = None;
        }
        let start = Event::new(start).expect("a start of a session that Hive named");
        assert_eq!(daemon.take(vec![start]).len(), 1);
        assert_eq!(
            kinds(&daemon.held()),
            ["session.started"],
            "a session without an id of its harness is no session by hand, so nothing opens: {INGEST}"
        );
    }

    /// The start of a worker of the session `harness_id`, named `name`, as an adapter writes it:
    /// keyed by the session and the harness's id of the worker.
    fn worker(daemon: &Daemon, harness_id: &str, worker: &str, name: &str) -> Event {
        let session = daemon.started(harness_id, 0);
        let host = session.session.expect("a session");
        let worker = ExternalId::from_reported(worker).expect("an id");
        let id = EventId::derived(&EventKey {
            session: host,
            kind: KindName::of::<agent::Started>(),
            harness_id: worker.clone(),
        });
        Event::new(EventFields {
            id,
            at: time(1),
            node: daemon.home.node,
            source: Source::Hook,
            run: session.run,
            agent: Some(AgentId::worker(host, &worker)),
            session: None,
            turn: None,
            actor: None,
            data: agent::Started {
                parent: session.agent,
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting: Hosting::InSession,
                brief: None,
                worker: Some(agent::Worker {
                    session: host,
                    harness_id: worker,
                }),
            }
            .into(),
        })
        .expect("the start of a worker keeps the rules of its kind")
    }

    /// The name that the tree holds for the worker `worker` of the session `coordinator`.
    fn name_of(daemon: &Daemon, worker: &str) -> String {
        let session = daemon.started("coordinator", 0).session.expect("a session");
        let worker = ExternalId::from_reported(worker).expect("an id");
        daemon
            .tree
            .agent(AgentId::worker(session, &worker))
            .map(|node| node.agent.name.as_str().to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn a_name_that_another_agent_of_the_run_holds_takes_the_first_free_number() {
        let mut daemon = Daemon::new();
        let start = daemon.started("coordinator", 0);
        // In the batch of the start, a worker and a worker named as the root agent that the
        // ingest opens there; in a later batch, a worker named as one of the tree, and one named
        // as one of the tree and as one that the batch gave before it.
        daemon.take(vec![
            start,
            worker(&daemon, "coordinator", "a1", "explore"),
            worker(&daemon, "coordinator", "a2", ROOT),
        ]);
        daemon.take(vec![
            worker(&daemon, "coordinator", "a3", "explore"),
            worker(&daemon, "coordinator", "a4", "explore"),
        ]);
        assert_eq!(
            ["a1", "a2", "a3", "a4"].map(|worker| name_of(&daemon, worker)),
            ["explore", "coordinator-2", "explore-2", "explore-3"],
            "an agent.started whose name another agent of the run holds takes <name>-<n>: {INGEST}"
        );
        // A name at the longest is cut to make room for its number.
        let longest = "w".repeat(MAX_LEN);
        daemon.take(vec![
            worker(&daemon, "coordinator", "a5", &longest),
            worker(&daemon, "coordinator", "a6", &longest),
        ]);
        assert_eq!(
            ["a5", "a6"].map(|worker| name_of(&daemon, worker)),
            [longest.clone(), format!("{}-2", "w".repeat(MAX_LEN - 2))]
        );
    }

    /// A writer that counts the batches that reach the store.
    struct Counted {
        store: MemoryStore,
        batches: Vec<usize>,
    }

    impl Writer for Counted {
        fn store(&self) -> StoreId {
            Writer::store(&self.store)
        }

        fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
            self.batches.push(batch.len());
            self.store.append(batch)
        }

        fn claim(
            &mut self,
            project: ProjectId,
            name: &RunName,
            run: RunId,
        ) -> Result<Claim, StoreError> {
            self.store.claim(project, name, run)
        }
    }

    /// A source of randomness that gives bytes a given number of times, and then none.
    struct Runs(AtomicU32);

    impl Entropy for Runs {
        fn draw(&self) -> Result<[u8; hive_core::id::RANDOM_BYTES], NoEntropy> {
            let left = self.0.load(Ordering::SeqCst);
            if left == 0 {
                return Err(NoEntropy);
            }
            self.0.store(left - 1, Ordering::SeqCst);
            Ok([u8::try_from(left).unwrap_or(0); hive_core::id::RANDOM_BYTES])
        }
    }

    #[test]
    fn a_batch_is_appended_whole() {
        let daemon = Daemon::new();
        let first = daemon.started("coordinator", 0);
        let second = daemon.started("reviewer", 1);
        let mut counted = Counted {
            store: MemoryStore::new(StoreId::new(
                draw(&daemon.clock, &daemon.entropy).expect("seeded entropy draws"),
            )),
            batches: Vec::new(),
        };
        let appended = daemon
            .ingest
            .take(
                vec![first.clone(), second.clone()],
                &Tree::default(),
                &mut counted,
                &daemon.clock,
                &daemon.entropy,
            )
            .expect("the ingest takes the batch");
        assert_eq!(
            counted.batches,
            [6],
            "the events of one observation and the starts that it opens are one append: {INGEST}"
        );
        assert!(
            appended
                .iter()
                .all(|appended| matches!(appended, Appended::New(_))),
            "{appended:?}"
        );
        // The second run cannot be opened, since the source gives the bytes of three ids alone:
        // nothing of the batch is appended, the first session's start included.
        let mut store = MemoryStore::new(StoreId::new(
            draw(&daemon.clock, &daemon.entropy).expect("seeded entropy draws"),
        ));
        let taken = daemon.ingest.take(
            vec![first, second],
            &Tree::default(),
            &mut store,
            &daemon.clock,
            &Runs(AtomicU32::new(3)),
        );
        assert!(matches!(taken, Err(NotTaken::NoEntropy(_))), "{taken:?}");
        assert_eq!(
            store
                .reader()
                .counts()
                .expect("the store in memory counts")
                .held,
            0,
            "a batch whose events cannot all be made appends nothing: {INGEST}"
        );
    }
}
