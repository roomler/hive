//! The ingest of a home over a store in memory: what it opens, files, records, checks and ends.
//!
//! Each test gives the ingest what an observation gives (`Given`), with a simulated clock, seeded
//! entropy and the seams of `Around` made for the test: a door that marks each text, a file system
//! that answers from a table, and a table of folders that declare a project. Then it reads the
//! store, and the tree that follows it, as the daemon holds them.
//!
//! A test that holds a store is a function of the store that it is given, `case`, which its
//! `#[test]` calls once for each store: the store in memory, and the store of block B08 once it
//! joins.

use core::num::NonZeroUsize;
use std::sync::atomic::{AtomicU8, Ordering};

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReadEvent, Source, agent,
    artifact, run, secret, session, tool, turn,
};
use hive_core::handle::SecretRef;
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::name::{HarnessName, RunName};
use hive_core::place::Folder;
use hive_core::plan::DefinitionVersion;
use hive_core::spine::{EndCause, Hosting};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{
    Appended, Claim, Entry, MemoryStore, Position, Reader, Scope, Store, StoreError, StoreId,
    Stored, Writer, catch_up,
};
use hive_store::ingest::attribute::{Declarations, NoDeclarations};
use hive_store::ingest::door::{Door, Open, Passed};
use hive_store::ingest::places::{Resolve, Unresolved};
use hive_store::ingest::{Around, CLOSE_AFTER_MS, Given, Home, Ingest, ROOT, Seen};
use hive_store::projections::tree::Tree;

/// Where a failure of the opening is mended.
const OPENING: &str = "Ingest::take_given and Batch::opens in crates/hive-store/src/ingest/mod.rs";

/// The folder that the sessions of the tests work in, an invented one in the home of the invented
/// owner `dev`.
const FOLDER: &str = "/home/dev/src/shopfront";

/// A time of the tests: a second after their start.
fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let since = Duration::from_millis(second * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

/// A new store in memory.
fn memory() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
}

/// The store of a daemon, with the batches and the claims that reached it counted.
struct Counted<S> {
    store: S,
    batches: usize,
    claims: usize,
}

impl<S: Store> Writer for Counted<S> {
    fn store(&self) -> StoreId {
        Writer::store(&self.store)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.batches += 1;
        self.store.append(batch)
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        self.claims += 1;
        self.store.claim(project, name, run)
    }
}

/// A home, its store and the tree that follows the store, as the daemon holds them, with the
/// seams of `Around`: the door open, a file system that resolves nothing and no folder that
/// declares a project, until a test sets its own.
struct Daemon<S> {
    home: Home,
    ingest: Ingest,
    store: Counted<S>,
    tree: Tree,
    reached: Option<Position>,
    clock: SimulatedClock,
    entropy: SeededEntropy,
    door: Box<dyn Door>,
    places: Box<dyn Resolve>,
    declarations: Box<dyn Declarations>,
}

impl<S: Store> Daemon<S> {
    fn new(store: S) -> Self {
        let clock = SimulatedClock::new(time(0));
        let entropy = SeededEntropy::new(7);
        let made = || draw(&clock, &entropy).expect("seeded entropy draws");
        let home = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        Self {
            home,
            ingest: Ingest::new(home),
            store: Counted {
                store,
                batches: 0,
                claims: 0,
            },
            tree: Tree::default(),
            reached: None,
            clock,
            entropy,
            door: Box::new(Open),
            places: Box::new(Unresolved),
            declarations: Box::new(NoDeclarations),
        }
    }

    /// Calls the ingest with what the daemon holds, and catches the tree up after it, as the
    /// daemon does after each batch.
    fn with<T>(
        &mut self,
        act: impl FnOnce(&Ingest, &Tree, &mut Counted<S>, &Around<'_>) -> T,
    ) -> T {
        let around = Around {
            clock: &self.clock,
            entropy: &self.entropy,
            door: self.door.as_ref(),
            places: self.places.as_ref(),
            declarations: self.declarations.as_ref(),
        };
        let done = act(&self.ingest, &self.tree, &mut self.store, &around);
        self.reached = catch_up(
            &mut self.tree,
            &self.store.store.reader(),
            self.reached.as_ref(),
        )
        .expect("the store reads");
        done
    }

    /// Takes what one observation gives, as the daemon does before it answers a hook.
    fn take(&mut self, given: impl Into<Given>) -> Vec<Appended> {
        let given = given.into();
        self.with(|ingest, tree, store, around| ingest.take_given(given, tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"))
    }

    /// Every event that the store holds, in the order of the log.
    fn held(&self) -> Vec<Stored> {
        let page = self
            .store
            .store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("the store reads");
        page.entries
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => Some(*stored),
                Entry::Left { .. } => None,
            })
            .collect()
    }
}

/// The event of a stored text.
fn event(stored: &Stored) -> &Event {
    match &stored.event {
        ReadEvent::Read(event) => event,
        ReadEvent::Unread(unread) => panic!("the store keeps an event unread: {unread:?}"),
    }
}

/// The kinds of the events, by their names.
fn kinds(held: &[Stored]) -> Vec<&'static str> {
    held.iter()
        .map(|stored| event(stored).data.name())
        .collect()
}

/// The data of the start of a run that the store holds at a place of the log.
fn run_started(held: &[Stored], at: usize) -> &run::Started {
    match &event(&held[at]).data {
        Data::RunStarted(data) => data,
        other => panic!("the log holds {} where a start of a run was", other.name()),
    }
}

/// The first eight hexadecimal digits of a run's id, which name a run that the ingest opened where
/// no input said the harness's id of its session.
fn own_digits(run: RunId) -> String {
    run.to_string()
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(8)
        .collect()
}

/// A session that the person started by hand, as the adapter of its harness names it.
struct ByHand {
    harness: HarnessName,
    harness_id: ExternalId,
    session: SessionId,
}

impl ByHand {
    fn new(harness_id: &str) -> Self {
        let harness: HarnessName = "claude-code".parse().expect("a name");
        let harness_id = ExternalId::from_reported(harness_id).expect("an id");
        let session = SessionId::derived(&harness, None, &harness_id);
        Self {
            harness,
            harness_id,
            session,
        }
    }

    /// The run that Hive makes up around the session.
    fn run(&self) -> RunId {
        RunId::derived(self.session)
    }

    /// The root agent that Hive makes up around the session.
    fn agent(&self) -> AgentId {
        AgentId::derived(self.session)
    }

    /// What an input said of the session: the harness's id of it, and the folder where the input
    /// said one, with the workspace that the adapter derives from it.
    fn seen(&self, node: NodeId, folder: Option<&str>) -> Seen {
        Seen {
            session: self.session,
            harness_id: self.harness_id.clone(),
            folder: folder.map(|text| {
                let folder = Folder::new(text).expect("a folder");
                let workspace = folder.workspace(node);
                (folder, workspace)
            }),
        }
    }

    /// The id of an event of the session of a kind keyed by its occurrence.
    fn key<K: Kind>(&self, harness_id: &ExternalId) -> EventId {
        EventId::derived(&EventKey {
            session: self.session,
            kind: KindName::of::<K>(),
            harness_id: harness_id.clone(),
        })
    }

    /// An event of the session, from a source, at a second of the tests.
    fn event(
        &self,
        node: NodeId,
        second: u64,
        source: Source,
        (id, turn): (EventId, Option<TurnId>),
        data: Data,
    ) -> Event {
        Event::new(EventFields {
            id,
            at: time(second),
            node,
            source,
            run: Some(self.run()),
            agent: Some(self.agent()),
            session: Some(self.session),
            turn,
            actor: None,
            data,
        })
        .expect("an event of a session by hand keeps the rules of its kind")
    }

    /// The start of the session, as a source of its harness writes it.
    fn start(&self, node: NodeId, second: u64, source: Source) -> Event {
        let data = session::Started {
            harness: self.harness.clone(),
            workspace: WorkspaceId::derived(node, FOLDER),
            harness_id: Some(self.harness_id.clone()),
        };
        let id = self.key::<session::Started>(&self.harness_id);
        self.event(node, second, source, (id, None), data.into())
    }

    /// The start of a turn of the session, by the harness's id of its prompt, from the hook.
    fn turn(&self, node: NodeId, second: u64, prompt: &str) -> Event {
        let prompt = ExternalId::from_reported(prompt).expect("an id");
        let turn = TurnId::derived(self.session, &prompt);
        let id = self.key::<turn::Started>(&prompt);
        let data = turn::Started {
            harness_id: Some(prompt),
        };
        self.event(node, second, Source::Hook, (id, Some(turn)), data.into())
    }

    /// A call of a tool in a turn of the session, as the transcript says it.
    fn call(&self, node: NodeId, second: u64, prompt: &str, call: &str) -> Event {
        let prompt = ExternalId::from_reported(prompt).expect("an id");
        let call = ExternalId::from_reported(call).expect("an id");
        let id = self.key::<tool::Called>(&call);
        let data = tool::Called {
            harness_id: Some(call),
            tool: ExternalId::from_reported("Bash").expect("an id"),
            class: None,
        };
        let turn = Some(TurnId::derived(self.session, &prompt));
        let source = Source::TranscriptImport;
        self.event(node, second, source, (id, turn), data.into())
    }

    /// The end of the session, as a source of its harness reports it.
    fn end(&self, node: NodeId, second: u64, source: Source) -> Event {
        let data = session::Ended {
            cause: EndCause::Closed {},
            harness_id: Some(self.harness_id.clone()),
        };
        let id = self.key::<session::Ended>(&self.harness_id);
        self.event(node, second, source, (id, None), data.into())
    }

    /// The start of a worker that the session started, as the hook of its harness writes it: keyed
    /// by the session and the harness's id of the worker, with no session in its envelope.
    fn worker(&self, node: NodeId, second: u64, worker: &str, name: &str) -> Event {
        let worker = ExternalId::from_reported(worker).expect("an id");
        Event::new(EventFields {
            id: self.key::<agent::Started>(&worker),
            at: time(second),
            node,
            source: Source::Hook,
            run: Some(self.run()),
            agent: Some(AgentId::worker(self.session, &worker)),
            session: None,
            turn: None,
            actor: None,
            data: agent::Started {
                parent: Some(self.agent()),
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting: Hosting::InSession,
                brief: None,
                worker: Some(agent::Worker {
                    session: self.session,
                    harness_id: worker,
                }),
            }
            .into(),
        })
        .expect("the start of a worker keeps the rules of its kind")
    }
}

/// The start of a run comes before every other event of it (K9 on #5): the first event of a
/// session started by hand that reaches the ingest, of any kind and from any source, opens the run
/// and its root agent before it, and a later start of the session opens nothing.
#[test]
fn a_first_event_of_an_unseen_session_opens_its_run_before_it() {
    fn case<S: Store>(make: impl Fn() -> S) {
        type First = fn(&ByHand, NodeId) -> Event;
        let firsts: [(&str, First); 3] = [
            ("a turn from the hook", |session, node| {
                session.turn(node, 7, "prompt-1")
            }),
            ("a call from the transcript", |session, node| {
                session.call(node, 7, "prompt-1", "call-1")
            }),
            ("an end from the status line", |session, node| {
                session.end(node, 7, Source::StatusLine)
            }),
        ];
        let session = ByHand::new("4f1c2a9e-conversation");
        for (what, first) in firsts {
            let mut daemon = Daemon::new(make());
            let node = daemon.home.node;
            let first = first(&session, node);
            daemon.take(vec![first.clone()]);
            let held = daemon.held();
            assert_eq!(
                kinds(&held),
                ["run.started", "agent.started", first.data.name()],
                "{what}, the first event of its session, opens the run and the root agent before it: {OPENING}"
            );
            for opened in [event(&held[0]), event(&held[1])] {
                assert_eq!(opened.source, Source::Hive, "Hive writes what it opens");
                assert_eq!(opened.node, node, "on the node of the home");
                assert_eq!(
                    opened.at, first.at,
                    "with no start of the session in the batch, at the time of {what}: {OPENING}"
                );
                assert_eq!(
                    opened.run,
                    Some(session.run()),
                    "the run derived from the session"
                );
                assert!(
                    !opened.id.is_derived(),
                    "Hive made the run and its agent up, so their starts have made ids"
                );
            }
            assert_eq!(
                event(&held[1]).agent,
                Some(session.agent()),
                "the root agent is the one derived from the session"
            );
            assert_eq!(
                run_started(&held, 0).name.to_string(),
                format!("session-{}", own_digits(session.run())),
                "with no harness's id of the session in the batch, the run is named by its own digits: {OPENING}"
            );

            daemon.take(vec![session.start(node, 0, Source::Hook)]);
            assert_eq!(
                kinds(&daemon.held()),
                [
                    "run.started",
                    "agent.started",
                    first.data.name(),
                    "session.started"
                ],
                "a start of a session whose run the tree holds opens nothing: {OPENING}"
            );
            let agents: Vec<AgentId> = daemon
                .tree
                .agents(session.run())
                .iter()
                .map(|node| node.agent.id)
                .collect();
            assert_eq!(agents, [session.agent()], "{what}");
            let sessions: Vec<SessionId> = daemon
                .tree
                .sessions(session.agent())
                .iter()
                .map(|session| session.id)
                .collect();
            assert_eq!(sessions, [session.session], "{what}");
        }
    }
    case(memory);
}

/// A worker whose `agent.started` names no session in its envelope is of the run derived from the
/// session that the batch names as seen, so it opens that run, and so does an event of the run
/// that names no session at all.
#[test]
fn a_worker_that_starts_before_its_session_opens_the_run_of_its_session() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let session = ByHand::new("8D2E-conversation");
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let worker = session.worker(node, 3, "a7c1", "explore");
        daemon.take(Given {
            events: vec![worker.clone()],
            seen: vec![session.seen(node, None)],
        });
        let held = daemon.held();
        assert_eq!(
            kinds(&held),
            ["run.started", "agent.started", "agent.started"],
            "the start of a worker before its session opens the run of the session and its root agent before it: {OPENING}"
        );
        assert_eq!(event(&held[0]).at, worker.at, "at the time of the worker");
        assert_eq!(event(&held[1]).agent, Some(session.agent()));
        assert_eq!(
            run_started(&held, 0).name.as_str(),
            "session-8d2econv",
            "named by the harness's id of the session that the input saw: {OPENING}"
        );
        let agents: Vec<(AgentId, Option<AgentId>, String)> = daemon
            .tree
            .agents(session.run())
            .iter()
            .map(|node| {
                (
                    node.agent.id,
                    node.agent.parent,
                    node.agent.name.to_string(),
                )
            })
            .collect();
        assert_eq!(
            agents,
            [
                (session.agent(), None, ROOT.to_owned()),
                (
                    worker.agent.expect("a worker"),
                    Some(session.agent()),
                    "explore".to_owned()
                ),
            ],
            "the worker stands under the root agent of its session"
        );
        daemon.take(vec![session.start(node, 5, Source::Hook)]);
        let opened = kinds(&daemon.held())
            .iter()
            .filter(|kind| **kind == "run.started")
            .count();
        assert_eq!(
            opened, 1,
            "the start of the session opens nothing: {OPENING}"
        );

        // Where no input says the session, the worker opens the run of the session of its key
        // all the same, and the run is named by its own digits.
        let mut unseen = Daemon::new(make());
        let node = unseen.home.node;
        unseen.take(vec![session.worker(node, 3, "a7c1", "explore")]);
        let held = unseen.held();
        assert_eq!(
            kinds(&held),
            ["run.started", "agent.started", "agent.started"],
            "{OPENING}"
        );
        assert_eq!(
            run_started(&held, 0).name.to_string(),
            format!("session-{}", own_digits(session.run()))
        );

        // An event of the run that names no session, in its envelope or in its key, such as a
        // commit that Hive records in the run, opens the run of the session that the batch names
        // as seen.
        let mut committed = Daemon::new(make());
        let node = committed.home.node;
        let commit = Event::new(EventFields {
            id: EventId::new(time(4), [0xc0; RANDOM_BYTES]),
            at: time(4),
            node,
            source: Source::Hive,
            run: Some(session.run()),
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: artifact::Produced {
                kind: artifact::ArtifactKind::Commit {
                    at: ExternalId::from_reported("3f9a0c1").expect("an id"),
                    workspace: None,
                },
                body: None,
                tasks: Vec::new(),
            }
            .into(),
        })
        .expect("a commit of the run keeps the rules of its kind");
        committed.take(Given {
            events: vec![commit],
            seen: vec![session.seen(node, None)],
        });
        let held = committed.held();
        assert_eq!(
            kinds(&held),
            ["run.started", "agent.started", "artifact.produced"],
            "an event that names no session opens the run of the session that the batch saw: {OPENING}"
        );
        assert_eq!(run_started(&held, 0).name.as_str(), "session-8d2econv");
    }
    case(memory);
}

/// A run opened from a later event takes its name from the harness's id of the session that the
/// input saw, as one opened from the start does, and is written at the time of that event. The
/// tree shows it started at the start of the session (`lineage.rs`).
#[test]
fn a_run_opened_from_a_later_event_is_named_as_one_opened_from_its_start() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let session = ByHand::new("Conversation-0042");

        let mut from_start = Daemon::new(make());
        let node = from_start.home.node;
        from_start.take(vec![session.start(node, 0, Source::Hook)]);
        let held = from_start.held();
        assert_eq!(kinds(&held)[..2], ["run.started", "agent.started"]);
        let named = run_started(&held, 0).name.clone();
        assert_eq!(named.as_str(), "session-conversa");
        assert_eq!(event(&held[0]).at, time(0), "at the time of the start");

        let mut later = Daemon::new(make());
        later.take(Given {
            events: vec![session.turn(node, 7, "prompt-2")],
            seen: vec![session.seen(node, None)],
        });
        let held = later.held();
        assert_eq!(
            kinds(&held),
            ["run.started", "agent.started", "turn.started"],
            "{OPENING}"
        );
        assert_eq!(
            run_started(&held, 0).name,
            named,
            "a run opened from a later event is named by the harness's id that the input saw, as one opened from the start: {OPENING}"
        );
        for opened in &held[..2] {
            assert_eq!(
                event(opened).at,
                time(7),
                "at the time of the event that opened it, where the batch holds no start: {OPENING}"
            );
        }

        // Where the batch holds the start of the session after the event that opens its run, the
        // run is named by the start and opened at its time.
        let mut both = Daemon::new(make());
        both.take(vec![
            session.turn(node, 7, "prompt-2"),
            session.start(node, 5, Source::Hook),
        ]);
        let held = both.held();
        assert_eq!(
            kinds(&held),
            [
                "run.started",
                "agent.started",
                "turn.started",
                "session.started"
            ],
            "{OPENING}"
        );
        assert_eq!(run_started(&held, 0).name, named, "{OPENING}");
        for opened in &held[..2] {
            assert_eq!(
                event(opened).at,
                time(5),
                "at the time of the start of the session that the batch holds: {OPENING}"
            );
        }
    }
    case(memory);
}

// The filing of the runs that the ingest opens: a table of the folders that declare a project, in
// place of the registry of block B11, and a file system of the tests that answers from a table.

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use hive_core::place::{Spelling, System};
use hive_store::ingest::places::Resolution;

/// Where a failure of the filing is mended.
const FILING: &str =
    "attribute::filed in crates/hive-store/src/ingest/attribute.rs, as Ingest::take_given calls it";

/// The folders that declare a project, each on its node, compared by the keys of their spellings
/// as the registry of block B11 compares them.
struct Declared(Vec<(NodeId, Spelling, ProjectId)>);

impl Declarations for Declared {
    fn declared(&self, node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        self.0
            .iter()
            .find(|(on, declares, _)| {
                *on == node
                    && declares.system() == folder.system()
                    && declares.key() == folder.key()
            })
            .map(|(_, _, project)| *project)
    }
}

/// The file system of a node of the tests: a folder of its table resolves as the table says, and
/// every other folder does not resolve. It counts how many times it is asked.
struct Answers {
    system: System,
    table: Vec<(Folder, Folder)>,
    asked: Arc<AtomicUsize>,
}

impl Answers {
    /// A file system of a system that resolves each folder of the table, as it is said, to the
    /// folder beside it, with the count of what it is asked.
    fn new(system: System, table: &[(&str, &str)]) -> (Self, Arc<AtomicUsize>) {
        let asked = Arc::new(AtomicUsize::new(0));
        let answers = Self {
            system,
            table: table
                .iter()
                .map(|(said, resolved)| (folder(said), folder(resolved)))
                .collect(),
            asked: Arc::clone(&asked),
        };
        (answers, asked)
    }
}

impl Resolve for Answers {
    fn system(&self) -> System {
        self.system
    }

    fn resolve(&self, folder: &Folder) -> Resolution {
        self.asked.fetch_add(1, Ordering::SeqCst);
        Resolution {
            resolved: self
                .table
                .iter()
                .find(|(said, _)| said == folder)
                .map(|(_, resolved)| resolved.clone()),
            ..Resolution::default()
        }
    }
}

/// A folder of the tests.
fn folder(text: &str) -> Folder {
    Folder::new(text).expect("a folder")
}

/// A folder in the home of the invented owner `dev` on a system, by its names below that home.
fn in_home(system: System, names: &[&str]) -> String {
    match system {
        System::Windows => format!("C:\\Users\\dev\\{}", names.join("\\")),
        System::MacOs => format!("/Users/dev/{}", names.join("/")),
        System::Linux => format!("/home/dev/{}", names.join("/")),
    }
}

/// A project that a folder of the tests declares.
fn project(number: u8) -> ProjectId {
    ProjectId::new(time(0), [number; RANDOM_BYTES])
}

/// The project of the run that the ingest opened around a session, as the one start of the run in
/// the log states it, with the tree and the store held to it: the tree shows the run in that
/// project, and the store gives the name of the run in that project to the run.
fn filed<S: Store>(daemon: &Daemon<S>, session: &ByHand) -> ProjectId {
    let starts: Vec<ProjectId> = daemon
        .held()
        .iter()
        .filter(|stored| event(stored).run == Some(session.run()))
        .filter_map(|stored| match &event(stored).data {
            Data::RunStarted(started) => Some(started.project),
            _ => None,
        })
        .collect();
    let [started_in] = starts.as_slice() else {
        panic!(
            "the ingest opens the run of a session once, and the log holds {} starts of it: {OPENING}",
            starts.len()
        );
    };
    let run = daemon
        .tree
        .run(session.run())
        .expect("the tree holds the run that the ingest opened");
    assert_eq!(
        run.project, *started_in,
        "the tree shows the run in the project of its start"
    );
    let holder = daemon
        .store
        .store
        .reader()
        .run_named(*started_in, &run.name)
        .expect("the store reads");
    assert_eq!(
        holder,
        Some(session.run()),
        "the ingest claims the name of the run in the project that it files the run under: Ingest::open in crates/hive-store/src/ingest/mod.rs"
    );
    *started_in
}

/// The project of a session is that of the nearest folder at or above its folder that declares
/// one on its node: the folder as the node resolves it, or as it was said where it does not
/// resolve, spelled by the rules of the node's system. A batch resolves each folder once, and the
/// name of the run is claimed in its project.
#[test]
fn a_session_in_a_declared_folder_belongs_to_the_nearest_project_above_it() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let (outer, inner, elsewhere, below) =
            (project(0xa1), project(0xa2), project(0xa3), project(0xa4));
        let other = NodeId::new(time(0), [0xee; RANDOM_BYTES]);
        for system in [System::Windows, System::MacOs, System::Linux] {
            let mut daemon = Daemon::new(make());
            let node = daemon.home.node;
            let at = |names: &[&str]| in_home(system, names);
            let declared = |names: &[&str]| Spelling::of(system, &folder(&at(names)));
            daemon.declarations = Box::new(Declared(vec![
                (node, declared(&["src"]), outer),
                (node, declared(&["src", "shopfront"]), inner),
                (other, declared(&["src", "shopfront", "web"]), elsewhere),
                (node, declared(&["src", "shopfront", "web", "docs"]), below),
            ]));
            let web = at(&["src", "shopfront", "web"]);
            let link = at(&["links", "web"]);
            let (answers, asked) = Answers::new(system, &[(link.as_str(), web.as_str())]);
            daemon.places = Box::new(answers);
            // The folder `web` spelled otherwise, as its system allows: separators, a dot and a
            // separator at the end, and on Windows the drive and the names in another case.
            let respelled = match system {
                System::Windows => "c:/users/DEV/Src/shopfront/./web/",
                System::MacOs => "/Users/dev//src/./shopfront/web/",
                System::Linux => "/home/dev//src/./shopfront/web/",
            };
            // The names of `web` in another case: the same folder on a system without case.
            let cased = at(&["SRC", "Shopfront", "Web"]);
            let cased_project = if system == System::Linux {
                daemon.home.unfiled
            } else {
                inner
            };
            let gone = at(&["src", "gone"]);
            let sessions = [
                (
                    ByHand::new("a1-conversation"),
                    respelled.to_owned(),
                    inner,
                    "a folder below the nearest folder that declares a project, spelled otherwise",
                ),
                (
                    ByHand::new("b2-conversation"),
                    link,
                    inner,
                    "a link that resolves to that folder, filed by the folder it resolves to",
                ),
                (
                    ByHand::new("c3-conversation"),
                    gone,
                    outer,
                    "a folder that does not resolve, filed by the folder as it was said",
                ),
                (
                    ByHand::new("d4-conversation"),
                    respelled.to_owned(),
                    inner,
                    "a second session in the first folder",
                ),
                (
                    ByHand::new("e5-conversation"),
                    cased,
                    cased_project,
                    "the names of the folder in another case, which Linux alone tells apart",
                ),
            ];
            daemon.take(Given {
                events: sessions
                    .iter()
                    .zip(1..)
                    .map(|((session, ..), second)| session.turn(node, second, "prompt-1"))
                    .collect(),
                seen: sessions
                    .iter()
                    .map(|(session, said, ..)| session.seen(node, Some(said.as_str())))
                    .collect(),
            });
            for (session, said, expected, what) in &sessions {
                assert_eq!(
                    filed(&daemon, session),
                    *expected,
                    "{system:?}, {what}: `{said}`: {FILING}"
                );
            }
            assert_eq!(
                asked.load(Ordering::SeqCst),
                4,
                "{system:?}: the batch resolves each of its four folders once: Remembered in crates/hive-store/src/ingest/attribute.rs"
            );
        }

        // The name of a run is claimed in the project that the run is filed under, so two runs of
        // two projects hold one name.
        let system = System::Linux;
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let unfiled = daemon.home.unfiled;
        daemon.declarations = Box::new(Declared(vec![(
            node,
            Spelling::of(system, &folder(&in_home(system, &["src", "shopfront"]))),
            inner,
        )]));
        daemon.places = Box::new(Answers::new(system, &[]).0);
        let declared = ByHand::new("notebook-left");
        let beside = ByHand::new("notebook-right");
        let web = in_home(system, &["src", "shopfront", "web"]);
        let notes = in_home(system, &["notes"]);
        daemon.take(Given {
            events: vec![
                declared.turn(node, 1, "prompt-1"),
                beside.turn(node, 2, "prompt-1"),
            ],
            seen: vec![
                declared.seen(node, Some(web.as_str())),
                beside.seen(node, Some(notes.as_str())),
            ],
        });
        assert_eq!(filed(&daemon, &declared), inner, "{FILING}");
        assert_eq!(filed(&daemon, &beside), unfiled, "{FILING}");
        for session in [&declared, &beside] {
            let run = daemon.tree.run(session.run()).expect("the run opened");
            assert_eq!(
                run.name.as_str(),
                "session-notebook",
                "each run holds the name in its own project: Ingest::open in crates/hive-store/src/ingest/mod.rs"
            );
        }
    }
    case(memory);
}

/// A session in a folder that no project declares on its node, a session whose folder no input
/// said, and a session that no input of the batch saw are filed under `unfiled`, and every event
/// of them is kept.
#[test]
fn a_session_that_no_project_declares_is_filed_under_unfiled_and_kept() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let system = System::Linux;
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let unfiled = daemon.home.unfiled;
        let other = NodeId::new(time(0), [0xee; RANDOM_BYTES]);
        let declared = |names: &[&str]| Spelling::of(system, &folder(&in_home(system, names)));
        daemon.declarations = Box::new(Declared(vec![
            (node, declared(&["src", "shopfront"]), project(0xb1)),
            (other, declared(&["notes"]), project(0xb2)),
        ]));
        daemon.places = Box::new(Answers::new(system, &[]).0);
        let beside = ByHand::new("f6-conversation");
        let elsewhere = ByHand::new("g7-conversation");
        let unsaid = ByHand::new("h8-conversation");
        let unseen = ByHand::new("i9-conversation");
        let sessions = [
            (
                &beside,
                "a folder beside a declared one, whose name begins with the name of that folder",
            ),
            (
                &elsewhere,
                "a folder that declares a project on another node alone",
            ),
            (&unsaid, "a session whose folder no input said"),
            (&unseen, "a session that no input of the batch saw"),
        ];
        let events: Vec<Event> = sessions
            .iter()
            .zip(1..)
            .map(|((session, _), second)| session.turn(node, second, "prompt-1"))
            .collect();
        let old = in_home(system, &["src", "shopfront-old"]);
        let notes = in_home(system, &["notes"]);
        let appended = daemon.take(Given {
            events: events.clone(),
            seen: vec![
                beside.seen(node, Some(old.as_str())),
                elsewhere.seen(node, Some(notes.as_str())),
                unsaid.seen(node, None),
            ],
        });
        assert!(
            appended
                .iter()
                .all(|appended| matches!(appended, Appended::New(_))),
            "a batch of sessions that no project declares is appended whole: {appended:?}"
        );
        let held = daemon.held();
        for given in &events {
            assert!(
                held.iter().any(|stored| event(stored).id == given.id),
                "the log keeps every event of a session filed under `unfiled`"
            );
        }
        for (session, what) in sessions {
            assert_eq!(filed(&daemon, session), unfiled, "{what}: {FILING}");
            let agents: Vec<AgentId> = daemon
                .tree
                .agents(session.run())
                .iter()
                .map(|node| node.agent.id)
                .collect();
            assert_eq!(agents, [session.agent()], "{what}");
        }

        // A later event of a session filed under `unfiled` is kept as well, and opens nothing.
        let later = beside.call(node, 9, "prompt-1", "call-1");
        let appended = daemon.take(Given {
            events: vec![later],
            seen: vec![beside.seen(node, Some(old.as_str()))],
        });
        assert!(
            matches!(appended.as_slice(), [Appended::New(_)]),
            "{appended:?}: {OPENING}"
        );
        assert_eq!(filed(&daemon, &beside), unfiled);
    }
    case(memory);
}

/// The project of a run is decided when the ingest opens the run, and its start carries it: a
/// project file written later, or a folder said later, moves no run, while a session that starts
/// after the project file is filed under its project.
#[test]
fn a_project_file_written_later_moves_no_run() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let system = System::Linux;
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let unfiled = daemon.home.unfiled;
        let shopfront = in_home(system, &["src", "shopfront"]);
        let said = Some(shopfront.as_str());
        daemon.places = Box::new(Answers::new(system, &[]).0);
        let before = ByHand::new("j1-conversation");
        let unsaid = ByHand::new("k2-conversation");
        daemon.take(Given {
            events: vec![
                before.turn(node, 1, "prompt-1"),
                unsaid.turn(node, 2, "prompt-1"),
            ],
            seen: vec![before.seen(node, said), unsaid.seen(node, None)],
        });
        assert_eq!(
            filed(&daemon, &before),
            unfiled,
            "no project file declares the folder yet"
        );
        assert_eq!(
            filed(&daemon, &unsaid),
            unfiled,
            "no input said the folder yet"
        );

        // The person writes `.hive/project.toml` in the folder of the sessions.
        let shop = project(0xc1);
        daemon.declarations = Box::new(Declared(vec![(
            node,
            Spelling::of(system, &folder(&shopfront)),
            shop,
        )]));
        let after = ByHand::new("l3-conversation");
        daemon.take(Given {
            events: vec![
                before.turn(node, 3, "prompt-2"),
                unsaid.turn(node, 4, "prompt-2"),
                after.turn(node, 5, "prompt-1"),
            ],
            seen: vec![
                before.seen(node, said),
                unsaid.seen(node, said),
                after.seen(node, said),
            ],
        });
        assert_eq!(
            filed(&daemon, &before),
            unfiled,
            "a project file written later moves no run: {OPENING}"
        );
        assert_eq!(
            filed(&daemon, &unsaid),
            unfiled,
            "a folder said later moves no run: {OPENING}"
        );
        assert_eq!(
            filed(&daemon, &after),
            shop,
            "a session that starts after the project file is filed under its project: {FILING}"
        );
        for session in [&before, &unsaid] {
            let run = daemon.tree.run(session.run()).expect("the run opened");
            let holder = daemon
                .store
                .store
                .reader()
                .run_named(shop, &run.name)
                .expect("the store reads");
            assert_eq!(
                holder, None,
                "the name of a run stays claimed in the project of its start alone"
            );
        }
    }
    case(memory);
}

// The record of what defined a run: the definitions that the declarations give for the project
// that the ingest files the run under, in place of the registry of block B11 that the daemon of
// block B14 asks.

/// Where a failure of the record of the definitions is mended.
const DEFINED: &str = "Ingest::open and Ingest::take_given in crates/hive-store/src/ingest/mod.rs";

/// The folders that declare a project, as `Declared` gives them, and the definitions that stood for
/// a run of each project that it knows.
struct Defining {
    declared: Declared,
    definitions: Vec<(ProjectId, run::Defined)>,
}

impl Declarations for Defining {
    fn declared(&self, node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        self.declared.declared(node, folder)
    }

    fn defined(&self, project: ProjectId) -> Option<run::Defined> {
        self.definitions
            .iter()
            .find(|(of, _)| *of == project)
            .map(|(_, defined)| defined.clone())
    }
}

/// The definitions of a run whose project file, of the project `project`, has the version of the
/// hexadecimal digit `digit`, beside the price table that Hive ships.
fn defined_by(project: ProjectId, digit: char) -> run::Defined {
    let version = |digit: char| {
        let text = format!("sha256:{}", String::from(digit).repeat(64));
        DefinitionVersion::new(ExternalId::try_from(text).expect("an external id"))
    };
    run::Defined {
        definitions: vec![
            run::Definition::Project {
                origin: run::DefinitionOrigin::Project { project },
                version: version(digit),
            },
            run::Definition::Prices {
                origin: run::DefinitionOrigin::Shipped {},
                version: version('0'),
            },
        ],
    }
}

/// The record of the definitions of the run of a session, with the start of its run and of its
/// root agent, held to where the ingest writes it: the one record of the run, in the log right
/// after the start of the run and before the start of the agent, from Hive, at the time of the
/// run's start, in the run and by nobody.
fn defined_of<S: Store>(daemon: &Daemon<S>, session: &ByHand) -> run::Defined {
    let held = daemon.held();
    let of_run: Vec<&Event> = held
        .iter()
        .map(event)
        .filter(|event| event.run == Some(session.run()))
        .collect();
    let records: Vec<(usize, &run::Defined)> = of_run
        .iter()
        .enumerate()
        .filter_map(|(at, event)| match &event.data {
            Data::RunDefined(defined) => Some((at, defined)),
            _ => None,
        })
        .collect();
    let [(at, defined)] = records.as_slice() else {
        panic!(
            "the ingest records the definitions of a run once, and the log holds {} records of it: {DEFINED}",
            records.len()
        );
    };
    assert_eq!(
        of_run
            .iter()
            .map(|event| event.data.name())
            .take(3)
            .collect::<Vec<_>>(),
        ["run.started", "run.defined", "agent.started"],
        "the record of the definitions comes right after the start of the run, in its batch: {DEFINED}"
    );
    let record = of_run[*at];
    assert_eq!(
        (
            record.source.clone(),
            record.actor.clone(),
            record.agent,
            record.at
        ),
        (Source::Hive, None, None, of_run[0].at),
        "Hive records the definitions in the run, by nobody, at the time of the run's start: {DEFINED}"
    );
    (*defined).clone()
}

/// A run that the ingest opens names the definitions that stood for a run of the project that it
/// is filed under, once, right after its start, and keeps them when the definitions change: a run
/// opened after the change names the new ones. Declarations that know no definitions give none,
/// and no record is written.
#[test]
fn a_run_names_the_definitions_of_its_project_once_right_after_its_start() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let system = System::Linux;
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let unfiled = daemon.home.unfiled;
        let shop = project(0xd1);
        let shopfront = in_home(system, &["src", "shopfront"]);
        let notes = in_home(system, &["notes"]);
        daemon.places = Box::new(Answers::new(system, &[]).0);
        let declared = || {
            Declared(vec![(
                node,
                Spelling::of(system, &folder(&shopfront)),
                shop,
            )])
        };
        daemon.declarations = Box::new(Defining {
            declared: declared(),
            definitions: vec![
                (shop, defined_by(shop, 'a')),
                (unfiled, defined_by(unfiled, 'b')),
            ],
        });
        let first = ByHand::new("m1-conversation");
        let beside = ByHand::new("n2-conversation");
        let given = Given {
            events: vec![
                first.turn(node, 1, "prompt-1"),
                beside.turn(node, 2, "prompt-1"),
            ],
            seen: vec![
                first.seen(node, Some(shopfront.as_str())),
                beside.seen(node, Some(notes.as_str())),
            ],
        };
        daemon.take(given.clone());
        assert_eq!(filed(&daemon, &first), shop, "{FILING}");
        assert_eq!(
            defined_of(&daemon, &first),
            defined_by(shop, 'a'),
            "a run names the definitions of the project that it is filed under: {DEFINED}"
        );
        assert_eq!(
            defined_of(&daemon, &beside),
            defined_by(unfiled, 'b'),
            "a run filed under unfiled names the definitions of unfiled: {DEFINED}"
        );
        let before = daemon.held().len();
        daemon.take(given);
        assert_eq!(
            daemon.held().len(),
            before,
            "a batch that comes again records no definitions again: {DEFINED}"
        );

        // The project file changes: the run that stands keeps its record, and a run that opens
        // after the change names the new version.
        daemon.declarations = Box::new(Defining {
            declared: declared(),
            definitions: vec![(shop, defined_by(shop, 'c'))],
        });
        let after = ByHand::new("o3-conversation");
        daemon.take(Given {
            events: vec![
                first.turn(node, 3, "prompt-2"),
                after.turn(node, 4, "prompt-1"),
            ],
            seen: vec![
                first.seen(node, Some(shopfront.as_str())),
                after.seen(node, Some(shopfront.as_str())),
            ],
        });
        assert_eq!(
            defined_of(&daemon, &first),
            defined_by(shop, 'a'),
            "a run keeps the definitions of its start: {DEFINED}"
        );
        assert_eq!(
            defined_of(&daemon, &after),
            defined_by(shop, 'c'),
            "a run that opens after the change names the new definitions: {DEFINED}"
        );

        // Declarations that know no definitions give none, and the ingest records none.
        daemon.declarations = Box::new(declared());
        let unknown = ByHand::new("p4-conversation");
        daemon.take(Given {
            events: vec![unknown.turn(node, 5, "prompt-1")],
            seen: vec![unknown.seen(node, Some(shopfront.as_str()))],
        });
        let kinds_of_run: Vec<&str> = daemon
            .held()
            .iter()
            .map(event)
            .filter(|event| event.run == Some(unknown.run()))
            .map(|event| event.data.name())
            .collect();
        assert_eq!(
            kinds_of_run.first().copied(),
            Some("run.started"),
            "the run opened"
        );
        assert!(
            !kinds_of_run.contains(&"run.defined"),
            "declarations that know no definitions give no record: {DEFINED}"
        );
    }
    case(memory);
}

/// The declarations of a node of the tests, as `Declared` gives them, with the count of what they
/// are asked and the system of each spelling that they are asked about.
struct Counting {
    declared: Declared,
    asked: Arc<std::sync::Mutex<Vec<System>>>,
}

impl Declarations for Counting {
    fn declared(&self, node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        self.asked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(folder.system());
        self.declared.declared(node, folder)
    }
}

/// A run is filed by the node of the event that opens it. The home asks its own file system and
/// its own declarations only about a folder of its own node: a session of another node that
/// starts in a folder of the same spelling as a declared folder of the home is filed under
/// `unfiled`, its folder is neither resolved nor spelled by the home, and the home writes no
/// record of its workspace. The same session on the home's node is filed under the project.
#[test]
fn a_run_of_another_node_is_filed_under_unfiled_and_asks_nothing_of_the_home() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let elsewhere = NodeId::new(time(0), [0xee; RANDOM_BYTES]);
        for system in [System::Linux, System::Windows] {
            let mut daemon = Daemon::new(make());
            let home = daemon.home.node;
            let unfiled = daemon.home.unfiled;
            let shop = project(0xd1);
            // The folder of the shop on the home, by the rules of its system: on a Linux home the
            // same text as the folder of the session of the other node.
            let here = in_home(system, &["src", "shopfront"]);
            let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
            daemon.declarations = Box::new(Counting {
                declared: Declared(vec![
                    (home, Spelling::of(system, &folder(&here)), shop),
                    (
                        elsewhere,
                        Spelling::of(System::Linux, &folder(FOLDER)),
                        shop,
                    ),
                ]),
                asked: Arc::clone(&asked),
            });
            let (answers, resolved) = Answers::new(system, &[(here.as_str(), here.as_str())]);
            daemon.places = Box::new(answers);
            let records = |daemon: &Daemon<S>| -> std::collections::BTreeSet<WorkspaceId> {
                daemon
                    .held()
                    .iter()
                    .filter_map(|stored| match &event(stored).data {
                        Data::WorkspaceRecorded(recorded) => Some(recorded.workspace),
                        _ => None,
                    })
                    .collect()
            };
            let asked_now = || {
                asked
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .clone()
            };

            // The reviewer's case: a session of another node, with what its own node saw of it.
            let remote = ByHand::new("remote-conversation");
            daemon.take(Given {
                events: vec![remote.start(elsewhere, 5, Source::Hook)],
                seen: vec![remote.seen(elsewhere, Some(FOLDER))],
            });
            assert_eq!(
                filed(&daemon, &remote),
                unfiled,
                "{system:?}: a run of another node is filed under unfiled: {FILING}"
            );
            assert_eq!(
                resolved.load(Ordering::SeqCst),
                0,
                "{system:?}: the home's file system is asked nothing of a folder of another node: {FILING}"
            );
            assert_eq!(
                asked_now(),
                [],
                "{system:?}: nothing of a folder of another node is spelled or declared by the home: {FILING}"
            );
            assert!(
                records(&daemon).is_empty(),
                "{system:?}: no record of a workspace of another node"
            );

            // An event of another node that comes with a folder that the home's node derived, and
            // an event of the home's node that comes with a folder that another node derived: each
            // is filed under unfiled. The record asks the folder alone, by the same test as the
            // filing (`Seen::folder_on`): the first folder is the home's, and the second is not.
            let crossed = ByHand::new("crossed-conversation");
            let mixed = ByHand::new("mixed-conversation");
            daemon.take(Given {
                events: vec![
                    crossed.start(elsewhere, 6, Source::Hook),
                    mixed.start(home, 7, Source::Hook),
                ],
                seen: vec![
                    crossed.seen(home, Some(FOLDER)),
                    mixed.seen(elsewhere, Some(FOLDER)),
                ],
            });
            assert_eq!(filed(&daemon, &crossed), unfiled, "{system:?}: {FILING}");
            assert_eq!(filed(&daemon, &mixed), unfiled, "{system:?}: {FILING}");
            assert_eq!(asked_now(), [], "{system:?}: {FILING}");

            // The same session on the home's own node is filed under the project, as before.
            let local = ByHand::new("local-conversation");
            daemon.take(Given {
                events: vec![local.start(home, 8, Source::Hook)],
                seen: vec![local.seen(home, Some(here.as_str()))],
            });
            assert_eq!(
                filed(&daemon, &local),
                shop,
                "{system:?}: a session of the home's node is filed by the home's declarations: {FILING}"
            );
            assert!(
                asked_now().iter().all(|asked| *asked == system),
                "{system:?}: the home spells a folder of its own node by the rules of its own system"
            );
            assert!(!asked_now().is_empty(), "{system:?}: {FILING}");
            assert_eq!(
                records(&daemon),
                [FOLDER, here.as_str()]
                    .map(|text| folder(text).workspace(home))
                    .into(),
                "{system:?}: the home records the workspaces of its own node alone"
            );
        }
    }
    case(memory);
}

/// A door of the tests. It writes the number of each text that it sees into the text, as a field
/// of the envelope that this build does not know, `door`, which reading keeps; and it adds after
/// each text a `secret.caught` of its own, at the door `stored`, as the sanitizer writes one.
struct Marking {
    node: NodeId,
    seen: AtomicU8,
}

impl Marking {
    /// The id of the event that the door adds after the text of this number.
    fn caught(number: u8) -> EventId {
        let mut random = [0; RANDOM_BYTES];
        random[0] = 0xd0;
        random[1] = number;
        EventId::new(time(0), random)
    }
}

impl Door for Marking {
    fn stored(&self, text: String) -> Passed {
        let number = self.seen.fetch_add(1, Ordering::SeqCst);
        let caught = Event::new(EventFields {
            id: Self::caught(number),
            at: time(0),
            node: self.node,
            source: Source::Hive,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: secret::Caught {
                secret: SecretRef::Pattern {
                    pattern: "test-key".parse().expect("a name"),
                    project: None,
                },
                door: secret::Door::Stored {},
                action: secret::Action::Masked,
            }
            .into(),
        })
        .expect("the event of the door keeps the rules of its kind");
        Passed {
            text: text.replacen('{', &format!("{{\"door\":{number},"), 1),
            also: vec![caught],
        }
    }
}

/// Every text passes the door before it is appended, and what the door adds follows it in the
/// same batch.
#[test]
fn every_text_passes_the_door_before_it_is_appended() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let session = ByHand::new("conversation-0007");
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        daemon.door = Box::new(Marking {
            node,
            seen: AtomicU8::new(0),
        });
        daemon.take(vec![session.turn(node, 7, "prompt-1")]);
        let held = daemon.held();
        assert_eq!(
            kinds(&held),
            [
                "run.started",
                "secret.caught",
                "agent.started",
                "secret.caught",
                "turn.started",
                "secret.caught"
            ],
            "each text that the ingest appends, the starts that it opens among them, is followed by what the door adds: Batch::pass in crates/hive-store/src/ingest/mod.rs"
        );
        for (number, pair) in (0..).zip(held.chunks(2)) {
            let marks: Vec<(&str, &str)> = event(&pair[0]).unknown_fields().collect();
            assert_eq!(
                marks,
                [("door", number.to_string().as_str())],
                "the store holds the text that the door gave, the text of number {number} in the order of the batch: Batch::pass in crates/hive-store/src/ingest/mod.rs"
            );
            assert_eq!(
                event(&pair[1]).id,
                Marking::caught(number),
                "what the door adds comes right after the text it passed"
            );
            assert_eq!(
                event(&pair[1]).unknown_fields().count(),
                0,
                "what the door adds does not pass the door again"
            );
        }
        let run = daemon.tree.run(session.run()).expect("the run opened");
        assert_eq!(
            run.name.to_string(),
            format!("session-{}", own_digits(session.run())),
            "the tree reads the texts that the door gave"
        );
    }
    case(memory);
}

/// A door that renames each run that the ingest opens, as a sanitizer could change a name that it
/// took for a secret: `session-` becomes `door-` in the text of each start of a run.
struct Renaming;

impl Door for Renaming {
    fn stored(&self, text: String) -> Passed {
        let text = if text.contains("\"kind\":\"run.started\"") {
            text.replacen("\"name\":\"session-", "\"name\":\"door-", 1)
        } else {
            text
        };
        Passed {
            text,
            also: Vec::new(),
        }
    }
}

/// A name is claimed as the stored text holds it: with a door that changes the name in the text of
/// the start of a run, the claim, the stored start and the name that the run holds agree, for a
/// run whose first name is free and for one whose first name, as the door gives it, another run
/// holds.
#[test]
fn a_run_holds_the_name_that_the_door_gave_its_start() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        daemon.door = Box::new(Renaming);
        // The two ids share their first eight letters, so that the second takes the name with the
        // digits of its run.
        let (one, two) = (ByHand::new("conversation-1"), ByHand::new("conversation-2"));
        daemon.take(vec![one.start(node, 1, Source::Hook)]);
        daemon.take(vec![two.start(node, 2, Source::Hook)]);
        let held = daemon.held();
        let reader = daemon.store.store.reader();
        let expected = [
            "door-conversa".to_owned(),
            format!("door-conversa-{}", own_digits(two.run())),
        ];
        for (session, expected) in [&one, &two].into_iter().zip(expected) {
            let stored: Vec<&run::Started> = (0..held.len())
                .filter(|at| event(&held[*at]).run == Some(session.run()))
                .filter(|at| matches!(event(&held[*at]).data, Data::RunStarted(_)))
                .map(|at| run_started(&held, at))
                .collect();
            let [stored] = stored.as_slice() else {
                panic!("the log holds one start of the run");
            };
            assert_eq!(
                stored.name.to_string(),
                expected,
                "the store holds the start as the door gave it"
            );
            assert_eq!(
                reader
                    .run_named(stored.project, &stored.name)
                    .expect("the store reads"),
                Some(session.run()),
                "the ingest claims the name that the stored start holds: Ingest::open in crates/hive-store/src/ingest/mod.rs"
            );
            assert_eq!(
                daemon
                    .tree
                    .name_held(session.run(), &reader)
                    .expect("the store reads"),
                Some(stored.name.clone()),
                "the run holds the name of its stored start"
            );
        }
        assert_eq!(
            daemon.store.claims, 3,
            "a claim for each name that the door gave"
        );
        let unfiled = daemon.home.unfiled;
        let never = "session-conversa".parse().expect("a name");
        assert_eq!(
            reader.run_named(unfiled, &never).expect("the store reads"),
            None,
            "no run holds a name that no stored start states: Ingest::open in crates/hive-store/src/ingest/mod.rs"
        );
        assert_eq!(
            reader.counts().expect("the store reads").contested,
            0,
            "no stored start states a name that another run holds"
        );
    }
    case(memory);
}

/// A batch that comes again writes nothing new: the store keeps out each event of an id that it
/// holds, and the ingest opens no second run, records no workspace a second time and claims no
/// second name.
#[test]
fn a_batch_that_comes_again_writes_nothing_new() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let session = ByHand::new("2b9f-conversation");
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let given = Given {
            events: vec![
                session.turn(node, 3, "prompt-1"),
                session.start(node, 2, Source::Hook),
                session.worker(node, 4, "a1", "explore"),
            ],
            seen: vec![session.seen(node, Some(FOLDER))],
        };
        let first = daemon.take(given.clone());
        assert!(
            first
                .iter()
                .all(|appended| matches!(appended, Appended::New(_))),
            "{first:?}"
        );
        let held: Vec<(EventId, &str)> = daemon
            .held()
            .iter()
            .map(|stored| (event(stored).id, event(stored).data.name()))
            .collect();
        let claims = daemon.store.claims;
        assert_eq!(
            claims, 1,
            "the ingest claims the name of the run that it opens"
        );

        let again = daemon.take(given);
        assert!(
            again
                .iter()
                .all(|appended| matches!(appended, Appended::Kept { differs: false })),
            "a batch that comes again gives only texts that the store holds, and nothing that the ingest made anew: {again:?}: {OPENING}"
        );
        let held_again: Vec<(EventId, &str)> = daemon
            .held()
            .iter()
            .map(|stored| (event(stored).id, event(stored).data.name()))
            .collect();
        assert_eq!(held_again, held, "the log is as it was");
        assert_eq!(
            daemon.store.claims, claims,
            "the ingest claims no second name: {OPENING}"
        );
        assert_eq!(daemon.store.batches, 2);
    }
    case(memory);
}

/// A workspace is recorded the first time that the ingest meets it, with what its node said, and
/// never again while the tree holds its record.
#[test]
fn a_workspace_is_recorded_once_with_what_its_node_said() {
    use std::collections::BTreeMap;

    use hive_core::event::workspace::Recorded;
    use hive_core::place::System;
    use hive_store::ingest::places::Resolution;

    /// Where a failure of the record is mended.
    const RECORD: &str = "Ingest::take_given, Ingest::records and Batch::unrecorded in crates/hive-store/src/ingest/mod.rs";

    /// A file system of the test that answers from a table, by the text of the folder, and
    /// resolves no other folder.
    struct Table {
        system: System,
        answers: BTreeMap<&'static str, Resolution>,
    }

    impl Resolve for Table {
        fn system(&self) -> System {
            self.system
        }

        fn resolve(&self, folder: &Folder) -> Resolution {
            self.answers
                .get(folder.as_str())
                .cloned()
                .unwrap_or_default()
        }
    }

    /// The data of a record that the log holds at a place.
    fn recorded(held: &[Stored], at: usize) -> &Recorded {
        match &event(&held[at]).data {
            Data::WorkspaceRecorded(data) => data,
            other => panic!("the log holds {} where a record was", other.name()),
        }
    }

    fn case<S: Store>(make: impl Fn() -> S) {
        let folder = |text: &str| Folder::new(text).expect("a folder");
        let said = Resolution {
            resolved: Some(folder("/srv/work/shopfront")),
            source: Some("259:3 /work/shopfront".to_owned()),
            checkout: Some(folder("/srv/work/shopfront")),
            repository: Some(folder("/srv/work/shopfront/.git")),
        };
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        daemon.places = Box::new(Table {
            system: System::Linux,
            answers: BTreeMap::from([(FOLDER, said)]),
        });
        daemon.clock.set(time(30));
        let first = ByHand::new("conversation-0101");
        let second = ByHand::new("conversation-0202");
        let unsaid = ByHand::new("conversation-0303");
        let gone = ByHand::new("conversation-0404");
        daemon.take(Given {
            events: vec![first.turn(node, 7, "prompt-1")],
            seen: vec![
                first.seen(node, Some(FOLDER)),
                second.seen(node, Some(FOLDER)),
                unsaid.seen(node, None),
                gone.seen(node, Some("/home/dev/src/gone")),
            ],
        });
        let held = daemon.held();
        assert_eq!(
            kinds(&held),
            [
                "run.started",
                "agent.started",
                "workspace.recorded",
                "turn.started",
                "workspace.recorded"
            ],
            "a workspace that the batch meets first is recorded once, before the first event that names a session seen in it, and at the end of the batch where no event names one: {RECORD}"
        );

        let workspace = WorkspaceId::derived(node, FOLDER);
        let before_turn = event(&held[2]);
        assert_eq!(
            recorded(&held, 2),
            &Recorded {
                workspace,
                system: System::Linux,
                folder: folder(FOLDER),
                resolved: Some(folder("/srv/work/shopfront")),
                source: Some(folder("259:3 /work/shopfront")),
                checkout: Some(folder("/srv/work/shopfront")),
                repository: Some(folder("/srv/work/shopfront/.git")),
            },
            "the record says the folder as the input said it, and what the file system of the node said of it: {RECORD}"
        );
        assert_eq!(
            before_turn.at,
            time(7),
            "at the time of the event that names the session"
        );
        assert_eq!(before_turn.node, node, "on the node of the home");
        assert_eq!(before_turn.source, Source::Hive);
        assert!(!before_turn.id.is_derived(), "with a made id");
        assert_eq!(
            (
                before_turn.run,
                before_turn.agent,
                before_turn.session,
                before_turn.turn,
                before_turn.actor.clone()
            ),
            (None, None, None, None, None),
            "outside any run, and with no actor"
        );

        let at_end = event(&held[4]);
        assert_eq!(
            recorded(&held, 4),
            &Recorded {
                workspace: WorkspaceId::derived(node, "/home/dev/src/gone"),
                system: System::Linux,
                folder: folder("/home/dev/src/gone"),
                resolved: None,
                source: None,
                checkout: None,
                repository: None,
            },
            "a folder that does not resolve is recorded with nothing resolved"
        );
        assert_eq!(
            at_end.at,
            time(30),
            "a record that no event of the batch places goes at the end, at the time of the clock: {RECORD}"
        );

        let place = daemon
            .tree
            .place(workspace)
            .expect("the tree places the workspace");
        assert_eq!(place.folder, folder("/srv/work/shopfront"));
        assert_eq!(place.workspace, workspace);
        assert_eq!(place.checkout, Some(folder("/srv/work/shopfront")));
        assert_eq!(place.repository, Some(folder("/srv/work/shopfront/.git")));

        // Once the tree holds the records, nothing is recorded again, and a workspace of another
        // node is never recorded here.
        let other = ByHand::new("conversation-0505");
        let elsewhere = Draw::given(time(0), [9; RANDOM_BYTES]).id(NodeId::new);
        daemon.take(Given {
            events: vec![
                first.turn(node, 40, "prompt-2"),
                second.turn(node, 41, "prompt-1"),
                other.turn(node, 42, "prompt-1"),
            ],
            seen: vec![
                first.seen(node, Some(FOLDER)),
                second.seen(node, Some(FOLDER)),
                gone.seen(node, Some("/home/dev/src/gone")),
                other.seen(elsewhere, Some("/home/dev/src/elsewhere")),
            ],
        });
        let recorded_again = daemon.held()[held.len()..]
            .iter()
            .filter(|stored| event(stored).data.name() == "workspace.recorded")
            .count();
        assert_eq!(
            recorded_again, 0,
            "a workspace that the tree holds a record of is not recorded again, and a daemon records the workspaces of its own node alone: {RECORD}"
        );
    }
    case(memory);
}

/// A run that the ingest opened closes as `closed`, with no actor, once every session of it, here
/// those of its root agent, has been ended for an hour, and a resume of a session takes the end
/// back.
#[test]
fn a_run_whose_root_agent_ended_an_hour_ago_closes() {
    use hive_core::spine::{RunEnd, RunOutcome};

    /// Where the close of a run is made.
    const CLOSE: &str =
        "Ingest::close_runs in crates/hive-store/src/ingest/ends.rs and Tree::to_close";

    /// The runs that the ingest closes on a tick at a second of the tests.
    fn tick<S: Store>(daemon: &mut Daemon<S>, second: u64) -> Vec<Appended> {
        daemon.clock.set(time(second));
        daemon
            .with(|ingest, tree, store, around| ingest.close_runs(tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest closed no run: {why:?}"))
    }

    fn case<S: Store>(make: impl Fn() -> S) {
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let by_hand = ByHand::new("closing");
        let hour = CLOSE_AFTER_MS / 1000;
        daemon.take(vec![
            by_hand.start(node, 0, Source::Hook),
            by_hand.turn(node, 5, "first"),
            by_hand.end(node, 10, Source::Hook),
        ]);
        let end_of_run = |daemon: &Daemon<S>| {
            daemon
                .tree
                .run(by_hand.run())
                .and_then(|run| run.end.clone())
        };

        let batches = daemon.store.batches;
        assert!(tick(&mut daemon, 10 + hour - 1).is_empty(), "{CLOSE}");
        assert_eq!(
            daemon.store.batches, batches,
            "a tick that closes nothing appends nothing"
        );
        // The tick comes later than the hour: the close is at the hour after the end.
        assert_eq!(tick(&mut daemon, 10 + hour + 50).len(), 1, "{CLOSE}");
        let held = daemon.held();
        let close = event(held.last().expect("an event"));
        assert_eq!(
            (
                &close.data,
                close.at,
                &close.source,
                &close.actor,
                close.run,
                close.agent
            ),
            (
                &Data::RunEnded(run::Ended {
                    outcome: RunOutcome::Closed
                }),
                time(10 + hour),
                &Source::Hive,
                &None,
                Some(by_hand.run()),
                None
            ),
            "{CLOSE}"
        );
        assert_eq!(
            end_of_run(&daemon),
            Some(RunEnd {
                at: time(10 + hour),
                outcome: RunOutcome::Closed
            })
        );
        assert!(tick(&mut daemon, 99_999).is_empty(), "a run closes once");

        // A resume of its session takes the close back, and its next end closes it again an hour
        // after that end.
        let made = |daemon: &Daemon<S>| draw(&daemon.clock, &daemon.entropy).expect("entropy");
        let resumed = session::Resumed {
            rotation: None,
            placement: None,
        };
        let resume = by_hand.event(
            node,
            hour + 100,
            Source::Hook,
            (made(&daemon).id(EventId::new), None),
            resumed.into(),
        );
        daemon.take(vec![resume]);
        assert_eq!(
            end_of_run(&daemon),
            None,
            "a resume takes the close back: {CLOSE}"
        );
        assert!(
            tick(&mut daemon, 99_999).is_empty(),
            "while the session goes on"
        );
        let ended = session::Ended {
            cause: EndCause::Closed {},
            harness_id: None,
        };
        let end = by_hand.event(
            node,
            hour + 200,
            Source::Hook,
            (made(&daemon).id(EventId::new), None),
            ended.into(),
        );
        daemon.take(vec![end]);
        assert_eq!(tick(&mut daemon, hour + 200 + hour).len(), 1);
        assert_eq!(
            end_of_run(&daemon),
            Some(RunEnd {
                at: time(hour + 200 + hour),
                outcome: RunOutcome::Closed
            })
        );
    }
    case(memory);
}

/// The close of a run follows the last end of its sessions, and stands only while that end stands. A
/// session found gone at 10:00 is lost at its last turn, at 9:30, and its run closes at 10:30. The
/// importer then brings what the transcript holds of the session: a call at 10:30, which takes back
/// the loss and the close with it, so that the run is open again and stays open while the session is live. The session's end at
/// 10:45 then closes the run at 11:45, and the close at 10:30 stands no more.
#[test]
fn a_close_is_taken_back_with_the_end_that_it_followed() {
    use hive_core::spine::{RunEnd, RunOutcome, SessionEnd};

    /// Where a close is held to the end that it followed.
    const FOLLOWS: &str =
        "Tree::run_end and Tree::closes_at in crates/hive-store/src/projections/tree/mod.rs";

    /// The second of the tests at a time of the day.
    fn at(hour: u64, minute: u64) -> u64 {
        (hour * 60 + minute) * 60
    }

    /// The runs that the ingest closes on a tick at a second of the tests.
    fn tick<S: Store>(daemon: &mut Daemon<S>, second: u64) -> Vec<Appended> {
        daemon.clock.set(time(second));
        daemon
            .with(|ingest, tree, store, around| ingest.close_runs(tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest closed no run: {why:?}"))
    }

    fn case<S: Store>(make: impl Fn() -> S) {
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let by_hand = ByHand::new("going-on");
        daemon.take(vec![
            by_hand.start(node, at(9, 0), Source::Hook),
            by_hand.turn(node, at(9, 30), "prompt-1"),
        ]);
        let end_of_run = |daemon: &Daemon<S>| {
            daemon
                .tree
                .run(by_hand.run())
                .and_then(|run| run.end.clone())
        };
        let end_of_session = |daemon: &Daemon<S>| {
            daemon
                .tree
                .sessions(by_hand.agent())
                .first()
                .and_then(|session| session.end.clone())
        };
        let closed = |second| {
            Some(RunEnd {
                at: time(second),
                outcome: RunOutcome::Closed,
            })
        };

        // Found gone at 10:00, the session is lost at its last sign of life, the turn at 9:30, and
        // its run closes an hour after that.
        daemon.clock.set(time(at(10, 0)));
        let lost = daemon
            .with(|ingest, tree, store, around| ingest.lost(by_hand.session, tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest wrote no loss: {why:?}"));
        assert_eq!(lost.len(), 1, "the session is lost at 9:30");
        assert_eq!(tick(&mut daemon, at(11, 0)).len(), 1);
        assert_eq!(end_of_run(&daemon), closed(at(10, 30)));

        // A call at 10:30 takes back the loss, and with it the close that followed the loss.
        daemon.take(vec![by_hand.call(node, at(10, 30), "prompt-2", "call-1")]);
        assert_eq!(end_of_session(&daemon), None, "the session went on");
        assert_eq!(
            end_of_run(&daemon),
            None,
            "the close is taken back with the end that it followed: {FOLLOWS}"
        );
        assert!(
            tick(&mut daemon, at(11, 30)).is_empty(),
            "no run closes while a session of it is live: {FOLLOWS}"
        );

        // The end that the harness reported, at 10:45, closes the run an hour after it.
        daemon.take(vec![by_hand.end(
            node,
            at(10, 45),
            Source::TranscriptImport,
        )]);
        assert_eq!(
            end_of_session(&daemon),
            Some(SessionEnd {
                at: time(at(10, 45)),
                cause: EndCause::Closed {},
            })
        );
        assert_eq!(
            end_of_run(&daemon),
            None,
            "the close at 10:30 followed an end that stands no more: {FOLLOWS}"
        );
        assert!(tick(&mut daemon, at(11, 44)).is_empty());
        assert_eq!(tick(&mut daemon, at(11, 50)).len(), 1);
        assert_eq!(
            end_of_run(&daemon),
            closed(at(11, 45)),
            "the run closes an hour after the end that stands: {FOLLOWS}"
        );
        assert!(tick(&mut daemon, at(13, 0)).is_empty(), "a run closes once");
    }
    case(memory);
}

/// A session whose process is gone ends as `lost` once, and not where it has ended. It ends at its
/// last sign of life, the turn at 5, and not at 20, when the daemon found its process gone: what
/// the harness did after its last event no source saw, and the time that the daemon took to look
/// is no time of the session.
#[test]
fn a_session_whose_process_is_gone_ends_as_lost_once() {
    use hive_core::spine::SessionEnd;

    /// Where the loss of a session is written.
    const LOST: &str = "Ingest::lost in crates/hive-store/src/ingest/ends.rs";

    /// What the ingest writes for a session whose process is gone.
    fn lost<S: Store>(daemon: &mut Daemon<S>, session: SessionId) -> Vec<Appended> {
        daemon
            .with(|ingest, tree, store, around| ingest.lost(session, tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest wrote no loss: {why:?}"))
    }

    fn case<S: Store>(make: impl Fn() -> S) {
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let (gone, ended) = (ByHand::new("gone"), ByHand::new("ended"));
        daemon.take(vec![
            gone.start(node, 0, Source::Hook),
            gone.turn(node, 5, "first"),
            ended.start(node, 0, Source::Hook),
            ended.end(node, 10, Source::Hook),
        ]);
        let end_of = |daemon: &Daemon<S>, by_hand: &ByHand| {
            daemon
                .tree
                .sessions(by_hand.agent())
                .iter()
                .find(|session| session.id == by_hand.session)
                .and_then(|session| session.end.clone())
        };

        daemon.clock.set(time(20));
        assert_eq!(lost(&mut daemon, gone.session).len(), 1, "{LOST}");
        let held = daemon.held();
        let loss = event(held.last().expect("an event"));
        let tree_of = (loss.run, loss.agent, loss.session);
        assert_eq!(
            (&loss.data, loss.at, &loss.source, &loss.actor, tree_of),
            (
                &Data::SessionEnded(session::Ended {
                    cause: EndCause::Lost {},
                    harness_id: None
                }),
                time(5),
                &Source::Hive,
                &None,
                (Some(gone.run()), Some(gone.agent()), Some(gone.session))
            ),
            "{LOST}"
        );
        let lost_at = Some(SessionEnd {
            at: time(5),
            cause: EndCause::Lost {},
        });
        assert_eq!(end_of(&daemon, &gone), lost_at);

        let batches = daemon.store.batches;
        daemon.clock.set(time(25));
        assert!(lost(&mut daemon, gone.session).is_empty(), "once: {LOST}");
        assert!(
            lost(&mut daemon, ended.session).is_empty(),
            "not where the session has ended"
        );
        let never = ByHand::new("never");
        assert!(
            lost(&mut daemon, never.session).is_empty(),
            "not where the tree holds no start of the session"
        );
        assert_eq!(daemon.store.batches, batches, "nothing appended");

        // An end that the harness reports later stands over the loss.
        daemon.take(vec![gone.end(node, 30, Source::Hook)]);
        assert_eq!(
            end_of(&daemon, &gone),
            Some(SessionEnd {
                at: time(30),
                cause: EndCause::Closed {},
            })
        );
    }
    case(memory);
}

/// A session that the import alone knows, as one that ran before Hive was installed, ends `lost` at
/// its last sign of life however late Hive presumes it lost, here three weeks after it: its time
/// stops there, and its run closes an hour after it. A line of its transcript that the import
/// brings later takes the end back with the close, and the next loss is at that line. Where the
/// last sign of life is a resume, the loss is a millisecond after it, since a resume at the time of
/// an end takes that end back.
#[test]
fn a_session_that_the_import_alone_knows_is_lost_at_its_last_event() {
    use hive_core::spine::{RunEnd, RunOutcome, SessionEnd};

    /// Where the time of the loss is chosen.
    const AT: &str = "Tree::lost_at in crates/hive-store/src/projections/tree/mod.rs";

    /// The loss that the ingest writes at a second of the tests.
    fn lost<S: Store>(daemon: &mut Daemon<S>, session: SessionId, second: u64) -> usize {
        daemon.clock.set(time(second));
        daemon
            .with(|ingest, tree, store, around| ingest.lost(session, tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest wrote no loss: {why:?}"))
            .len()
    }

    /// The runs that the ingest closes on a tick at a second of the tests.
    fn tick<S: Store>(daemon: &mut Daemon<S>, second: u64) -> usize {
        daemon.clock.set(time(second));
        daemon
            .with(|ingest, tree, store, around| ingest.close_runs(tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest closed no run: {why:?}"))
            .len()
    }

    fn case<S: Store>(make: impl Fn() -> S) {
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let hour = CLOSE_AFTER_MS / 1000;
        let weeks = 21 * 24 * hour;
        let quiet = ByHand::new("quiet");
        daemon.take(vec![
            quiet.start(node, 0, Source::TranscriptImport),
            quiet.call(node, 600, "prompt-1", "call-1"),
        ]);
        let end_of_session = |daemon: &Daemon<S>| {
            daemon
                .tree
                .sessions(quiet.agent())
                .first()
                .and_then(|session| session.end.clone())
        };
        let end_of_run =
            |daemon: &Daemon<S>| daemon.tree.run(quiet.run()).and_then(|run| run.end.clone());
        let lost_at = |at: Timestamp| {
            Some(SessionEnd {
                at,
                cause: EndCause::Lost {},
            })
        };
        let closed = |at: Timestamp| {
            Some(RunEnd {
                at,
                outcome: RunOutcome::Closed,
            })
        };
        let close_after = Duration::from_millis(CLOSE_AFTER_MS).expect("an hour");

        assert_eq!(lost(&mut daemon, quiet.session, weeks), 1);
        assert_eq!(end_of_session(&daemon), lost_at(time(600)), "{AT}");
        assert_eq!(tick(&mut daemon, weeks), 1, "the run closes");
        assert_eq!(end_of_run(&daemon), closed(time(600 + hour)));
        assert_eq!(lost(&mut daemon, quiet.session, weeks + 60), 0, "once");

        // A later line of the transcript takes the loss back, and the close with it.
        daemon.take(vec![quiet.call(node, 900, "prompt-1", "call-2")]);
        assert_eq!(end_of_session(&daemon), None, "the session went on");
        assert_eq!(end_of_run(&daemon), None, "the close followed the loss");
        assert_eq!(
            tick(&mut daemon, weeks + 120),
            0,
            "a live session closes no run"
        );
        assert_eq!(lost(&mut daemon, quiet.session, weeks + 180), 1);
        assert_eq!(end_of_session(&daemon), lost_at(time(900)), "{AT}");
        assert_eq!(tick(&mut daemon, weeks + 240), 1);
        assert_eq!(end_of_run(&daemon), closed(time(900 + hour)));

        // A resume takes the loss back, and the next loss is a millisecond after it.
        let made = draw(&daemon.clock, &daemon.entropy).expect("entropy");
        let resumed = session::Resumed {
            rotation: None,
            placement: None,
        };
        let resume = quiet.event(
            node,
            1200,
            Source::Hook,
            (made.id(EventId::new), None),
            resumed.into(),
        );
        daemon.take(vec![resume]);
        assert_eq!(end_of_session(&daemon), None, "the session was resumed");
        assert_eq!(lost(&mut daemon, quiet.session, weeks + 300), 1);
        let after_resume = time(1200)
            .checked_add(Duration::from_millis(1).expect("a millisecond"))
            .expect("a time");
        assert_eq!(end_of_session(&daemon), lost_at(after_resume), "{AT}");
        assert_eq!(tick(&mut daemon, weeks + 360), 1);
        assert_eq!(
            end_of_run(&daemon),
            closed(after_resume.checked_add(close_after).expect("a time"))
        );
    }
    case(memory);
}

/// A session whose last event is after the time of the clock, as where the clock of its harness
/// runs ahead, is lost at the time of the clock: Hive presumes no end later than its own time.
#[test]
fn a_loss_is_never_after_the_clock() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut daemon = Daemon::new(make());
        let node = daemon.home.node;
        let ahead = ByHand::new("ahead");
        daemon.take(vec![
            ahead.start(node, 0, Source::Hook),
            ahead.turn(node, 90, "first"),
        ]);
        daemon.clock.set(time(60));
        let lost = daemon
            .with(|ingest, tree, store, around| ingest.lost(ahead.session, tree, store, around))
            .unwrap_or_else(|why| panic!("the ingest wrote no loss: {why:?}"));
        assert_eq!(lost.len(), 1);
        let held = daemon.held();
        let loss = event(held.last().expect("an event"));
        assert_eq!(
            loss.at,
            time(60),
            "Ingest::lost in crates/hive-store/src/ingest/ends.rs"
        );
    }
    case(memory);
}

// The addresses of the agents of a run: the log keeps the name of each start as the harness
// reported it, and the tree numbers the agents of a run that share a name by the time of their
// starts, whatever the order in which the starts arrive.

use hive_core::event::ReportKey;
use hive_core::event::session::{Derivation, DerivedHow, ReportOn};
use hive_core::spine::{Agent, check_agents};
use proptest::collection::vec as many;
use proptest::prelude::{Just, Strategy, any, prop_assert, prop_assert_eq};
use proptest::test_runner::TestRunner;

/// Where the address of an agent is given.
const ADDRESS: &str = "Tree::address in crates/hive-store/src/projections/tree/mod.rs";

impl ByHand {
    /// A report of the importer on the start of the session: the session continues another under
    /// a new id of the harness.
    fn continues(&self, node: NodeId, second: u64, continued: &ByHand) -> Event {
        let about = self.key::<session::Started>(&self.harness_id);
        let id = EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<session::Reported>(),
            source: Source::TranscriptImport,
        });
        let data = session::Reported {
            about,
            on: ReportOn::Started {
                model: None,
                effort: None,
                account: None,
                derived_from: Some(vec![Derivation {
                    how: DerivedHow::Resumed,
                    session: continued.harness_id.clone(),
                }]),
            },
        };
        self.event(
            node,
            second,
            Source::TranscriptImport,
            (id, None),
            data.into(),
        )
    }

    /// The id of a worker that the session started, by the harness's id of it.
    fn worker_id(&self, worker: &str) -> AgentId {
        AgentId::worker(
            self.session,
            &ExternalId::from_reported(worker).expect("an id"),
        )
    }
}

/// The agents of a run as the tree lists them, an absorbed run giving those of the run that
/// absorbed it, after they are held to the rule of the agents of a run: an address names one
/// agent (`check_agents`).
fn agents_of<S: Store>(daemon: &Daemon<S>, run: RunId) -> Vec<Agent> {
    let agents: Vec<Agent> = daemon
        .tree
        .agents(run)
        .iter()
        .map(|node| node.agent.clone())
        .collect();
    let shown = daemon.tree.run(run).expect("the run is held");
    assert_eq!(
        check_agents(shown.id, shown.shape.as_ref(), &agents),
        Ok(()),
        "no two agents of a run hold one address: {ADDRESS}"
    );
    agents
}

/// The id and the address of each agent.
fn addressed(agents: &[Agent]) -> Vec<(AgentId, String)> {
    agents
        .iter()
        .map(|agent| (agent.id, agent.name.as_str().to_owned()))
        .collect()
}

/// A daemon that took the events, each batch with what the inputs said of the sessions.
fn fed_in<S: Store>(store: S, batches: &[Vec<Event>], seen: &[Seen]) -> Daemon<S> {
    let mut daemon = Daemon::new(store);
    for events in batches {
        daemon.take(Given {
            events: events.clone(),
            seen: seen.to_vec(),
        });
    }
    daemon
}

/// Two workers of one type, the first started before the second: their addresses are the same in
/// time order and where the hook of the first was dropped and the importer filled its start after
/// the start of the second, and so is every agent of the tree.
#[test]
fn the_address_of_a_worker_does_not_follow_the_order_of_arrival() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let one = ByHand::new("conversation-one");
        let node = Daemon::new(make()).home.node;
        let events = [
            one.start(node, 1, Source::Hook),
            one.worker(node, 2, "w1", "explore"),
            one.worker(node, 3, "w2", "explore"),
        ];
        let seen = [one.seen(node, None)];
        let tree_of = |order: &[usize]| -> Vec<Agent> {
            let batches: Vec<Vec<Event>> =
                order.iter().map(|at| vec![events[*at].clone()]).collect();
            agents_of(&fed_in(make(), &batches, &seen), one.run())
        };
        let in_time = tree_of(&[0, 1, 2]);
        assert_eq!(
            addressed(&in_time),
            [
                (one.agent(), ROOT.to_owned()),
                (one.worker_id("w1"), "explore".to_owned()),
                (one.worker_id("w2"), "explore-2".to_owned()),
            ],
            "the first of a name keeps it, and the second by its start takes <name>-2: {ADDRESS}"
        );
        assert_eq!(
            tree_of(&[0, 2, 1]),
            in_time,
            "a start filled after a gap takes the address of its time: {ADDRESS}"
        );
    }
    case(memory);
}

/// A property, from `hive_core::strategy::config()`: the starts of one run, the start of its
/// session and of workers whose names are drawn from a few, some of which share a time, give the
/// same addresses in any order of arrival, cut into any batches, and no two agents of the run hold
/// one.
#[test]
fn any_order_of_the_starts_of_a_run_gives_the_same_addresses() {
    fn case<S: Store>(make: impl Fn() -> S) {
        const NAMES: [&str; 3] = ["explore", "explore-2", "review"];
        let one = ByHand::new("conversation-one");
        let node = Daemon::new(make()).home.node;
        let seen = [one.seen(node, None)];
        let events_of = |workers: &[(usize, u64)]| -> Vec<Event> {
            core::iter::once(one.start(node, 1, Source::Hook))
                .chain(workers.iter().enumerate().map(|(at, (name, second))| {
                    one.worker(node, *second, &format!("w{at}"), NAMES[*name])
                }))
                .collect()
        };
        let drawn = many((0..NAMES.len(), 2..5_u64), 1..7).prop_flat_map(|workers| {
            let order: Vec<usize> = (0..=workers.len()).collect();
            let len = order.len();
            (
                Just(workers),
                Just(order).prop_shuffle(),
                many(any::<bool>(), len),
            )
        });
        TestRunner::new(hive_core::strategy::config())
            .run(&drawn, |(workers, order, cuts)| {
                let events = events_of(&workers);
                let whole = agents_of(
                    &fed_in(make(), core::slice::from_ref(&events), &seen),
                    one.run(),
                );
                let mut batches: Vec<Vec<Event>> = vec![Vec::new()];
                for (at, cut) in order.iter().zip(&cuts) {
                    if let Some(batch) = batches.last_mut() {
                        batch.push(events[*at].clone());
                    }
                    if *cut {
                        batches.push(Vec::new());
                    }
                }
                batches.retain(|batch| !batch.is_empty());
                let arrived = agents_of(&fed_in(make(), &batches, &seen), one.run());
                prop_assert_eq!(addressed(&arrived), addressed(&whole), "{}", ADDRESS);
                prop_assert!(arrived.len() == workers.len() + 1, "every agent is listed");
                Ok(())
            })
            .unwrap_or_else(|why| panic!("{why}"));
    }
    case(memory);
}

/// A session continued under a new id of the harness, each generation with a worker of one type:
/// whether the lineage of the second generation comes before or after the start of its worker,
/// the run that the first opened holds the root agent, `explore` and `explore-2`, and no two
/// agents of it share an address once the join is known.
#[test]
fn a_worker_of_a_continued_session_takes_its_address_in_the_run_that_it_joins() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let first = ByHand::new("first");
        let second = ByHand::new("second");
        let node = Daemon::new(make()).home.node;
        let events = [
            first.start(node, 0, Source::Hook),
            first.worker(node, 1, "w1", "explore"),
            second.start(node, 10, Source::Hook),
            second.continues(node, 10, &first),
            second.worker(node, 11, "w2", "explore"),
        ];
        let seen = [first.seen(node, None), second.seen(node, None)];
        let expected = [
            (first.agent(), ROOT.to_owned()),
            (first.worker_id("w1"), "explore".to_owned()),
            (second.worker_id("w2"), "explore-2".to_owned()),
        ];
        for order in [
            [0, 1, 2, 3, 4],
            [0, 1, 2, 4, 3],
            [2, 4, 3, 1, 0],
            [4, 1, 0, 3, 2],
        ] {
            let batches: Vec<Vec<Event>> =
                order.iter().map(|at| vec![events[*at].clone()]).collect();
            let daemon = fed_in(make(), &batches, &seen);
            for run in [first.run(), second.run()] {
                assert_eq!(
                    addressed(&agents_of(&daemon, run)),
                    expected,
                    "{order:?}: the address of a worker is given over the run as its joins make it: {ADDRESS}"
                );
            }
        }
    }
    case(memory);
}

// The workspace that shows a place: the workspace of the earliest start of a session in it, and
// never the workspace of the earliest record, whose time follows the order of arrival.

use hive_store::projections::tree::places::Place;

/// Where the workspace that shows a place is chosen.
const SHOWN: &str = "Places::shown in crates/hive-store/src/projections/tree/places.rs";

impl ByHand {
    /// The start of the session in a folder of its node, as a source of its harness writes it.
    fn start_in(&self, node: NodeId, second: u64, source: Source, folder: &str) -> Event {
        let data = session::Started {
            harness: self.harness.clone(),
            workspace: WorkspaceId::derived(node, folder),
            harness_id: Some(self.harness_id.clone()),
        };
        let id = self.key::<session::Started>(&self.harness_id);
        self.event(node, second, source, (id, None), data.into())
    }
}

/// Two spellings of one folder on a Linux node: a link to it and the folder itself.
const LINK: &str = "/home/dev/link";
const SHOP: &str = "/srv/shopfront";

/// A file system of a Linux node on which the link resolves to the folder, and a third folder is
/// another place.
fn linked() -> Box<dyn Resolve> {
    let (answers, _) = Answers::new(
        System::Linux,
        &[(LINK, SHOP), (SHOP, SHOP), ("/srv/other", "/srv/other")],
    );
    Box::new(answers)
}

/// The place of each workspace that the tree holds a record of, and the workspace of each
/// placement of each session, in the orders of the tree.
fn shown_by<S: Store>(
    daemon: &Daemon<S>,
    workspaces: &[WorkspaceId],
    sessions: &[&ByHand],
) -> (Vec<Option<Place>>, Vec<Vec<WorkspaceId>>) {
    let places = workspaces
        .iter()
        .map(|workspace| daemon.tree.place(*workspace))
        .collect();
    let placements = sessions
        .iter()
        .map(|session| {
            daemon
                .tree
                .placements(session.session)
                .iter()
                .map(|(_, placement)| placement.workspace())
                .collect()
        })
        .collect();
    (places, placements)
}

/// The reviewer's case: two spellings of one folder, the link in the first session and the folder
/// in the second. The transcript of the first, read later, holds its start and its earliest call;
/// the second starts after it. Fed in time order, with the hooks first, and in a third order, the
/// place shows the workspace of the first session, and so does every placement in it, though the
/// records of the two workspaces are dated otherwise in each order. Without the starts of the
/// sessions, the place shows its least workspace in every order.
#[test]
fn the_workspace_that_shows_a_place_does_not_follow_the_order_of_arrival() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let one = ByHand::new("conversation-one");
        let two = ByHand::new("conversation-two");
        let node = Daemon::new(make()).home.node;
        let (w1, w2) = (
            WorkspaceId::derived(node, LINK),
            WorkspaceId::derived(node, SHOP),
        );
        for started in [true, false] {
            let starts = |session: &ByHand, second, source, folder| {
                started.then(|| session.start_in(node, second, source, folder))
            };
            let batches = [
                Given {
                    events: starts(&one, 5, Source::TranscriptImport, LINK)
                        .into_iter()
                        .chain([one.call(node, 5, "prompt-1", "call-1")])
                        .collect(),
                    seen: vec![one.seen(node, Some(LINK))],
                },
                Given {
                    events: starts(&two, 7, Source::Hook, SHOP)
                        .into_iter()
                        .chain([two.turn(node, 7, "prompt-1")])
                        .collect(),
                    seen: vec![two.seen(node, Some(SHOP))],
                },
                Given {
                    events: vec![one.turn(node, 10, "prompt-2")],
                    seen: vec![one.seen(node, Some(LINK))],
                },
            ];
            let fed = |order: &[usize]| {
                let mut daemon = Daemon::new(make());
                daemon.places = linked();
                for at in order {
                    daemon.take(batches[*at].clone());
                }
                daemon
            };
            let in_time = fed(&[0, 1, 2]);
            let shown = in_time.tree.place(w1).map(|place| place.workspace);
            let expected = if started { w1 } else { w1.min(w2) };
            assert_eq!(
                shown,
                Some(expected),
                "started: {started}: the place shows the workspace of its earliest session, or its least workspace: {SHOWN}"
            );
            assert_eq!(in_time.tree.place(w2), in_time.tree.place(w1));
            let whole = shown_by(&in_time, &[w1, w2], &[&one, &two]);
            if started {
                assert_eq!(
                    whole.1,
                    [vec![w1], vec![w1]],
                    "every placement in the place"
                );
            }
            for order in [[2, 1, 0], [1, 2, 0]] {
                assert_eq!(
                    shown_by(&fed(&order), &[w1, w2], &[&one, &two]),
                    whole,
                    "started: {started}, {order:?}: the same events give the same place: {SHOWN}"
                );
            }
        }
    }
    case(memory);
}

/// A property, from `hive_core::strategy::config()`: sessions in spellings of two folders, one
/// folder spelt two ways, each with a start or none and a turn, at times of which some are shared,
/// give the same places and the same workspace for each placement in any order of arrival, cut
/// into any batches.
#[test]
fn any_order_of_the_batches_gives_the_same_places() {
    fn case<S: Store>(make: impl Fn() -> S) {
        const FOLDERS: [&str; 3] = [LINK, SHOP, "/srv/other"];
        let node = Daemon::new(make()).home.node;
        let sessions: Vec<ByHand> = ["a", "b", "c", "d"].map(ByHand::new).into();
        let workspaces: Vec<WorkspaceId> = FOLDERS
            .iter()
            .map(|folder| WorkspaceId::derived(node, folder))
            .collect();
        let drawn = many(
            (0..FOLDERS.len(), proptest::option::of(1..4_u64), 1..6_u64),
            1..5,
        )
        .prop_flat_map(|drawn| {
            let events: usize = drawn
                .iter()
                .map(|(_, start, _)| 1 + usize::from(start.is_some()))
                .sum();
            let order: Vec<usize> = (0..events).collect();
            (
                Just(drawn),
                Just(order).prop_shuffle(),
                many(any::<bool>(), events),
            )
        });
        TestRunner::new(hive_core::strategy::config())
            .run(&drawn, |(drawn, order, cuts)| {
                // Each event with what its input said of its session.
                let mut given: Vec<(Event, Seen)> = Vec::new();
                for ((folder, start, turn), session) in drawn.iter().zip(&sessions) {
                    let seen = session.seen(node, Some(FOLDERS[*folder]));
                    if let Some(second) = start {
                        let started =
                            session.start_in(node, *second, Source::Hook, FOLDERS[*folder]);
                        given.push((started, seen.clone()));
                    }
                    given.push((session.turn(node, *turn, "prompt-1"), seen));
                }
                let fed = |batches: &[Vec<usize>]| {
                    let mut daemon = Daemon::new(make());
                    daemon.places = linked();
                    for batch in batches {
                        let mut seen: Vec<Seen> = Vec::new();
                        for at in batch {
                            if !seen.iter().any(|held| held.session == given[*at].1.session) {
                                seen.push(given[*at].1.clone());
                            }
                        }
                        daemon.take(Given {
                            events: batch.iter().map(|at| given[*at].0.clone()).collect(),
                            seen,
                        });
                    }
                    daemon
                };
                let held: Vec<&ByHand> = sessions.iter().take(drawn.len()).collect();
                let whole = fed(&[(0..given.len()).collect()]);
                let mut batches: Vec<Vec<usize>> = vec![Vec::new()];
                for (at, cut) in order.iter().zip(&cuts) {
                    if let Some(batch) = batches.last_mut() {
                        batch.push(*at);
                    }
                    if *cut {
                        batches.push(Vec::new());
                    }
                }
                batches.retain(|batch| !batch.is_empty());
                prop_assert_eq!(
                    shown_by(&fed(&batches), &workspaces, &held),
                    shown_by(&whole, &workspaces, &held),
                    "{}",
                    SHOWN
                );
                Ok(())
            })
            .unwrap_or_else(|why| panic!("{why}"));
    }
    case(memory);
}

/// On Linux and macOS a folder that holds `..` and did not resolve names no folder above it by its
/// text, since only the file system knows the folder that `..` leaves: its run is filed under
/// `unfiled`, though a project is declared at the name before the `..`. The same folder, once its
/// node resolves it, is filed by the folder that it resolved to. On Windows `..` takes away the
/// name before it, as Windows reads a path by its text, so the folder is filed by that reading.
/// The rules of each system run on every system.
#[test]
fn a_folder_above_a_parent_name_is_not_known_by_its_text() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let (proj, other, src) = (project(0xc1), project(0xc2), project(0xc3));
        for system in [System::Linux, System::MacOs, System::Windows] {
            let reported = in_home(system, &["src", "proj", "..", "other"]);
            let declared = |node: NodeId, at: &[(&[&str], ProjectId)]| -> Box<dyn Declarations> {
                Box::new(Declared(
                    at.iter()
                        .map(|(names, project)| {
                            let spelling = Spelling::of(system, &folder(&in_home(system, names)));
                            (node, spelling, *project)
                        })
                        .collect(),
                ))
            };
            let filed_with = |table: &[(&str, &str)], at: &[(&[&str], ProjectId)]| {
                let mut daemon = Daemon::new(make());
                let node = daemon.home.node;
                daemon.declarations = declared(node, at);
                daemon.places = Box::new(Answers::new(system, table).0);
                let one = ByHand::new("conversation-dotdot");
                daemon.take(Given {
                    events: vec![one.start(node, 1, Source::Hook)],
                    seen: vec![one.seen(node, Some(&reported))],
                });
                (filed(&daemon, &one), daemon.home.unfiled)
            };
            let (filed_under, unfiled) = filed_with(&[], &[(&["src", "proj"], proj)]);
            if system == System::Windows {
                let (by_text, _) = filed_with(&[], &[(&["src", "other"], other)]);
                assert_eq!(by_text, other, "Windows reads .. by its text: {FILING}");
                assert_eq!(filed_under, unfiled, "{system:?}");
            } else {
                assert_eq!(
                    filed_under, unfiled,
                    "{system:?}: {reported} did not resolve and names no folder above it: Spelling::ancestors in crates/hive-core/src/place/mod.rs"
                );
                let (above_src, _) = filed_with(&[], &[(&["src"], src)]);
                assert_eq!(
                    above_src, unfiled,
                    "{system:?}: not under a folder further above either"
                );
            }
            // Resolved, the folder is filed by what it resolved to.
            let resolved = in_home(system, &["src", "other"]);
            let table = [(reported.as_str(), resolved.as_str())];
            let declarations: [(&[&str], ProjectId); 2] =
                [(&["src", "proj"], proj), (&["src"], src)];
            let (filed_under, _) = filed_with(&table, &declarations);
            assert_eq!(
                filed_under, src,
                "{system:?}: {reported} resolved to {resolved}, under the project of src: {FILING}"
            );
        }
    }
    case(memory);
}

/// A session that telemetry names before any hook, as the second session of the recorded sitting
/// `i1-sitting` (decisions T153 and T155): the requests of telemetry, the start of the session by
/// a hook, and the reading of cost that the views of the API make.
mod telemetry_first {
    use hive_core::account::Account;
    use hive_core::cost::{Billing, Count, TokenCountFields, TokenCounts};
    use hive_core::event::{ReportKey, model_request};
    use hive_core::placement::DialSetting;
    use hive_core::spine::Session;
    use hive_store::contract::rebuild;
    use hive_store::projections::cost::Cost;
    use hive_store::projections::cost::amounts::Amounts;
    use hive_store::projections::cost::day::Zone;
    use hive_store::projections::cost::spine::Spine;
    use hive_testkit::runner::bench;
    use hive_testkit::scenario::expand::MODEL;

    use super::*;

    /// Where the meeting of a session is written, and where the tree takes it.
    const MEETING: &str = "Ingest::met in crates/hive-store/src/ingest/mod.rs, and Tree::session_opened in crates/hive-store/src/projections/tree/mod.rs";

    impl ByHand {
        /// A request of the session that telemetry writes, a side request such as the title, at a
        /// second of the tests: its `model_request.completed` under the id derived from the
        /// harness's id of the request, and telemetry's report on it.
        fn side_request(&self, node: NodeId, second: u64, request: &str) -> [Event; 2] {
            let request = ExternalId::from_reported(request).expect("an id");
            let about = self.key::<model_request::Completed>(&request);
            let count = |n: u64| Count::new(n).expect("a count");
            let tokens = TokenCounts::new(TokenCountFields {
                input: count(1_000),
                output: count(100),
                cache_read: Count::ZERO,
                cache_write: Vec::new(),
            })
            .expect("a count of tokens");
            let completed = model_request::Completed {
                harness_id: Some(request),
                model: DialSetting::from_reported(MODEL).expect("a model"),
                tokens,
                billing: Billing::NONE,
            };
            let completed = self.event(
                node,
                second,
                Source::Telemetry,
                (about, None),
                completed.into(),
            );
            [completed, self.report(node, second, about)]
        }

        /// Telemetry's report on a request of the main thread, whose `model_request.completed`
        /// only the transcript writes, at a second of the tests.
        fn main_thread_report(&self, node: NodeId, second: u64, request: &str) -> Event {
            let request = ExternalId::from_reported(request).expect("an id");
            self.report(node, second, self.key::<model_request::Completed>(&request))
        }

        /// Telemetry's report on the request of an id.
        fn report(&self, node: NodeId, second: u64, about: EventId) -> Event {
            let id = EventId::reported(&ReportKey {
                about,
                kind: KindName::of::<model_request::Reported>(),
                source: Source::Telemetry,
            });
            let data = model_request::Reported {
                about,
                on: model_request::ReportOn::Completed {
                    asked: None,
                    effort: None,
                    first_token: None,
                    duration: Some(Duration::from_millis(900).expect("a duration")),
                    thinking: None,
                    harness_cost: None,
                },
            };
            self.event(node, second, Source::Telemetry, (id, None), data.into())
        }

        /// Takes what telemetry gives of the session, as the daemon hands it with the harness of
        /// the adapter that read it (`Ingest::take_given_of`).
        fn hand<S: Store>(&self, daemon: &mut Daemon<S>, events: Vec<Event>) {
            let node = daemon.home.node;
            self.hand_given(daemon, self.told(node, events));
        }

        /// Takes a batch with the harness of the session given, as the daemon hands what an
        /// adapter read (`Ingest::take_given_of`).
        fn hand_given<S: Store>(&self, daemon: &mut Daemon<S>, given: Given) {
            let harness = self.harness.clone();
            daemon
                .with(|ingest, tree, store, around| {
                    ingest.take_given_of(Some(&harness), given, tree, store, around)
                })
                .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"));
        }

        /// What telemetry says of the session as it observes it: the harness's id, and no folder.
        fn told(&self, node: NodeId, events: Vec<Event>) -> Given {
            Given {
                events,
                seen: vec![self.seen(node, None)],
            }
        }
    }

    /// The sessions of the root agent of a session started by hand, as the tree holds them.
    fn sessions<S: Store>(daemon: &Daemon<S>, by_hand: &ByHand) -> Vec<Session> {
        daemon
            .tree
            .sessions(by_hand.agent())
            .into_iter()
            .cloned()
            .collect()
    }

    /// The sums of cost of a run and of the whole log, as the views of the API read them: the lines
    /// of the projection of cost against the tree of the moment (`hive_api::server::views`).
    fn sums<S: Store>(daemon: &Daemon<S>, run: RunId) -> (Amounts, Amounts, Amounts) {
        let mut cost = Cost::new(bench::prices(Timestamp::MIN), Zone::utc());
        rebuild(&mut cost, &daemon.store.store.reader()).expect("the store reads");
        let spine = Spine::of(&daemon.tree);
        let accounts: Vec<Account> = Vec::new();
        let read = cost.lines(&spine, &accounts);
        let (mut of_run, mut total) = (Amounts::default(), Amounts::default());
        for line in &read.lines {
            total.add(&line.amounts);
            if line.run == run {
                of_run.add(&line.amounts);
            }
        }
        (of_run, total, read.waiting)
    }

    /// A session that telemetry alone names is a session of the log: the ingest opens its run, its
    /// root agent and the session itself at its first event, the session shows under its root
    /// agent in the workspace of no folder of its node, as started when Hive met it, and its
    /// request counts in its session, its run and the sums of the log. A hook that comes later
    /// fills its folder and its start, with no second session, no second run and no second
    /// meeting, and a rebuild of the tree from the log shows the same.
    #[test]
    fn a_session_that_telemetry_alone_names_is_a_session_of_the_log() {
        fn case<S: Store>(make: impl Fn() -> S) {
            let mut daemon = Daemon::new(make());
            let node = daemon.home.node;
            // The first session of the sitting is hooked.
            let hooked = ByHand::new("first-conversation");
            daemon.take(Given {
                events: vec![hooked.start(node, 1, Source::Hook)],
                seen: vec![hooked.seen(node, Some(FOLDER))],
            });
            let side = ByHand::new("second-conversation");
            // Two batches of telemetry: the session is met in the first, which opens its run,
            // and in no other.
            side.hand(
                &mut daemon,
                side.side_request(node, 10, "req_title").to_vec(),
            );
            side.hand(
                &mut daemon,
                vec![side.main_thread_report(node, 11, "req_main")],
            );
            let held = daemon.held();
            let of_side: Vec<&'static str> = held
                .iter()
                .filter(|stored| event(stored).run == Some(side.run()))
                .map(|stored| event(stored).data.name())
                .collect();
            assert_eq!(
                of_side,
                [
                    "run.started",
                    "agent.started",
                    "session.met",
                    "model_request.completed",
                    "model_request.reported",
                    "model_request.reported",
                ],
                "the ingest meets the session once, right after the run and its root agent: {MEETING}"
            );
            let [session] =
                sessions(&daemon, &side)
                    .try_into()
                    .unwrap_or_else(|all: Vec<Session>| {
                        panic!(
                            "one session under the root agent, not {}: {MEETING}",
                            all.len()
                        )
                    });
            assert_eq!(session.id, side.session);
            assert_eq!(session.harness_id, Some(side.harness_id.clone()));
            assert_eq!(session.started_at, time(10), "started when Hive met it");
            assert_eq!(
                session.placement.workspace(),
                WorkspaceId::unplaced(node),
                "in the workspace of no folder of its node until a source says its folder"
            );
            assert!(
                !daemon.tree.started(side.session),
                "a meeting is no start, so a hook writes the start: {MEETING}"
            );
            let (run, total, waiting) = sums(&daemon, side.run());
            assert_eq!(
                (run.requests, run.unpriced),
                (1, 0),
                "the side request counts in the run of its session, at a known cost"
            );
            assert!(run.money > 0, "the side request has a cost: {run:?}");
            assert_eq!(total.money, run.money, "and in the sums of the log");
            assert_eq!(waiting.requests, 0, "no request waits for its session");

            // A hook of the session comes later, with its folder.
            daemon.take(Given {
                events: vec![side.start(node, 30, Source::Hook)],
                seen: vec![side.seen(node, Some(FOLDER))],
            });
            let check = |daemon: &Daemon<S>, when: &str| {
                let [session] =
                    sessions(daemon, &side)
                        .try_into()
                        .unwrap_or_else(|all: Vec<Session>| {
                            panic!(
                                "{when}: one session after the hook, not {}: {MEETING}",
                                all.len()
                            )
                        });
                assert_eq!(session.id, side.session, "{when}");
                assert_eq!(
                    session.placement.workspace(),
                    WorkspaceId::derived(node, FOLDER),
                    "{when}: the start says the folder, over the meeting: {MEETING}"
                );
                assert_eq!(
                    session.started_at,
                    time(30),
                    "{when}: the start says the start"
                );
                assert!(daemon.tree.started(side.session), "{when}");
            };
            check(&daemon, "after the hook");
            let held = daemon.held();
            let count = |kind: &str| {
                held.iter()
                    .filter(|stored| event(stored).run == Some(side.run()))
                    .filter(|stored| event(stored).data.name() == kind)
                    .count()
            };
            assert_eq!(
                (
                    count("run.started"),
                    count("session.met"),
                    count("session.started")
                ),
                (1, 1, 1),
                "one run, one meeting and one start: {OPENING}"
            );
            let (run, total, _) = sums(&daemon, side.run());
            assert_eq!(run.requests, 1, "the request still counts once in its run");
            assert_eq!(total.money, run.money);

            // The projections rebuilt from the log, as after a restart, show the same.
            let mut tree = Tree::default();
            rebuild(&mut tree, &daemon.store.store.reader()).expect("the store reads");
            daemon.tree = tree;
            check(&daemon, "after a rebuild");
        }
        case(memory);
    }

    /// The harness of a meeting is the one that the caller gives, where it derives the session.
    /// Without it the ingest writes no meeting, though the tree holds a start of another session of
    /// the harness, and the session waits for its start, as before: a harness guessed from the
    /// tree would make the log depend on the order in which the batches came. With the harness
    /// given, a batch that starts the session writes no meeting, wherever the start stands in it.
    #[test]
    fn the_harness_of_a_meeting_is_the_one_that_the_caller_gives() {
        fn case<S: Store>(make: impl Fn() -> S) {
            let met = |daemon: &Daemon<S>| {
                kinds(&daemon.held())
                    .iter()
                    .filter(|kind| **kind == "session.met")
                    .count()
            };
            let side = ByHand::new("only-told");
            let hooked = ByHand::new("hooked");
            // No harness given, with a start of the harness in the tree.
            let mut daemon = Daemon::new(make());
            let node = daemon.home.node;
            daemon.take(vec![hooked.start(node, 1, Source::Hook)]);
            daemon.take(side.told(node, side.side_request(node, 10, "req_title").to_vec()));
            assert_eq!(met(&daemon), 0, "no harness is given: {MEETING}");
            assert!(
                sessions(&daemon, &side).is_empty(),
                "the session waits for its start"
            );
            // The harness given by the caller.
            let mut daemon = Daemon::new(make());
            side.hand(
                &mut daemon,
                side.side_request(node, 10, "req_title").to_vec(),
            );
            assert_eq!(
                met(&daemon),
                1,
                "the harness given derives the session: {MEETING}"
            );
            assert_eq!(sessions(&daemon, &side).len(), 1);
            // A harness given that does not derive the session is not taken for it.
            let mut daemon = Daemon::new(make());
            let given = side.told(node, side.side_request(node, 10, "req_title").to_vec());
            let other: HarnessName = "codex".parse().expect("a name");
            daemon
                .with(|ingest, tree, store, around| {
                    ingest.take_given_of(Some(&other), given, tree, store, around)
                })
                .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"));
            assert_eq!(
                met(&daemon),
                0,
                "another harness does not derive it: {MEETING}"
            );
            assert!(sessions(&daemon, &side).is_empty());
            // The harness given, and the batch starts the session: a start of a hook on its own,
            // and telemetry with the start of its session after it, write no meeting.
            let mut daemon = Daemon::new(make());
            hooked.hand_given(
                &mut daemon,
                Given {
                    events: vec![hooked.start(node, 40, Source::Hook)],
                    seen: vec![hooked.seen(node, Some(FOLDER))],
                },
            );
            assert_eq!(
                met(&daemon),
                0,
                "a batch that starts its session meets it in no event: {MEETING}"
            );
            assert!(daemon.tree.started(hooked.session));
            let mut events = side.side_request(node, 50, "req_title").to_vec();
            events.push(side.start(node, 51, Source::Hook));
            side.hand_given(
                &mut daemon,
                Given {
                    events,
                    seen: vec![side.seen(node, Some(FOLDER))],
                },
            );
            assert_eq!(
                met(&daemon),
                0,
                "the start later in the batch is a start of the session: {MEETING}"
            );
            assert!(daemon.tree.started(side.session));
        }
        case(memory);
    }

    /// A run is filed by the event that opens it (`docs/concepts/run.md`, adopted runs): the run of
    /// a session that telemetry opened, which names no folder, is filed under unfiled work, and a
    /// later hook that names a folder that a project declares does not file it again, before a
    /// rebuild and after it. A session whose hook comes first is filed by its folder.
    #[test]
    fn a_run_that_telemetry_opened_stays_filed_under_unfiled_work() {
        fn case<S: Store>(make: impl Fn() -> S) {
            let shop = project(0xb1);
            let mut daemon = Daemon::new(make());
            let node = daemon.home.node;
            let system = daemon.places.system();
            daemon.declarations = Box::new(Declared(vec![(
                node,
                Spelling::of(system, &folder(FOLDER)),
                shop,
            )]));
            let told_first = ByHand::new("told-first");
            told_first.hand(
                &mut daemon,
                told_first.side_request(node, 10, "req_a").to_vec(),
            );
            daemon.take(Given {
                events: vec![told_first.start(node, 20, Source::Hook)],
                seen: vec![told_first.seen(node, Some(FOLDER))],
            });
            let hooked_first = ByHand::new("hooked-first");
            daemon.take(Given {
                events: vec![hooked_first.start(node, 30, Source::Hook)],
                seen: vec![hooked_first.seen(node, Some(FOLDER))],
            });
            hooked_first.hand(
                &mut daemon,
                hooked_first.side_request(node, 40, "req_b").to_vec(),
            );
            let unfiled = daemon.home.unfiled;
            assert_eq!(
                (filed(&daemon, &told_first), filed(&daemon, &hooked_first)),
                (unfiled, shop),
                "a run is filed once, by the event that opens it: {FILING}"
            );
            let mut tree = Tree::default();
            rebuild(&mut tree, &daemon.store.store.reader()).expect("the store reads");
            let projects = |tree: &Tree| {
                [&told_first, &hooked_first]
                    .map(|by_hand| tree.run(by_hand.run()).map(|run| run.project))
            };
            assert_eq!(
                projects(&tree),
                projects(&daemon.tree),
                "a rebuild files the same"
            );
        }
        case(memory);
    }
}
