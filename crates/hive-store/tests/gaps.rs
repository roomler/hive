//! Gap recovery under the fault proxy: when hooks were missed, the importer's events fill the gap.
//!
//! A sample is played on the bench with the hooks and the transcript of every session. The hook
//! texts go one at a time through the core of the fault proxy of the kit (`hive_testkit::proxy::
//! Core`), each at its time, with a plan of faults drawn for each message (`Faults`): passed,
//! dropped, repeated, held after later messages, or stalled. What the core delivers goes through
//! the ingest in that order, after Hive's own texts, and then the texts of the transcript, as the
//! importer gives them. The reference is the tree of the whole play.
//!
//! A fact that only a hook states, as the end of a session, the start of a worker of the fake
//! harness and the end of a turn, has no other source to fill its gap. So the tree after recovery
//! is held to the tree of every text that reached the ingest from any source: where the plan
//! drops no hook whose fact the transcript does not state, that is the reference itself, and the
//! strategy draws such plans as often as the others. A hook text whose id no text of the
//! transcript has states such a fact. The transcript of the fake harness gives no start of a
//! session, and a report has an id of its own source, so the starts and the reports of the hooks
//! are among them.
//!
//! A test that holds a store is a function of the store that it is given, `case`, which its
//! `#[test]` calls once for each store: the store in memory, and the store on SQLite of block B08.
//! Each store on SQLite that a case makes lies in a home of the kit of its own, so that no store
//! reads what another wrote. The reference is read on the store in memory for both. A property
//! test runs fewer cases on SQLite than in memory ([`on_disk`]), and the first draws every sample
//! on both. The two property tests run in parts ([`Part`]), each a test of its own, since on Windows
//! each of them in one piece took up to the three minutes after which nextest stops a test.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, mpsc};

use core::num::NonZeroUsize;

use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, ReadEvent, Source, agent, session,
    turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::name::RunName;
use hive_core::placement::Placement;
use hive_core::spine::{Agent, AgentEnd, Run, Session};
use hive_core::strategy::config;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{
    Appended, BlobError, Blobs, Claim, Counts, Difference, Entry, MemoryStore, Page, Passed,
    Position, ReadError, Reader, Scope, Store, StoreError, StoreId, Stored, Writer, catch_up,
};
use hive_store::ingest::{Around, Given, Home, Ingest, Seen};
use hive_store::log::writer::{Log, Running};
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Online, State, StateAt};
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_store::sqlite::{Durability, SqliteReader, SqliteStore};
use hive_testkit::fake::engine::{Surface, Surfaces};
use hive_testkit::golden::samples::Sample;
use hive_testkit::proxy::{Core, Fault, Faults, Unit};
use hive_testkit::runner::bench::play;
use hive_testkit::runner::home;
use hive_testkit::scenario::expand::expand;
use hive_testkit::scenario::read::read_file;
use proptest::collection::vec;
use proptest::prelude::{Just, Strategy, prop_assert_eq, prop_oneof};
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use serde_json::value::RawValue;
use uuid::Uuid;

/// How long a node counts as online after its last report: the hour that the bench states.
const ONLINE_FOR_MS: u64 = 3_600_000;

/// The time at which the home of a test is made, before any sample starts.
fn made_at() -> Timestamp {
    Timestamp::from_unix_millis(1_893_484_800_000).expect("a time")
}

/// A time of the tests: a second after the home was made.
fn time(second: u64) -> Timestamp {
    let since = Duration::from_millis(second * 1000).expect("a duration");
    made_at().checked_add(since).expect("a time")
}

/// A time some milliseconds after another.
fn later(at: Timestamp, millis: u64) -> Timestamp {
    at.checked_add(Duration::from_millis(millis).expect("a duration"))
        .expect("a time")
}

/// A new store in memory.
fn memory() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(made_at(), [7; RANDOM_BYTES])))
}

/// A store on SQLite in a home of the kit of its own, which no other store of the tests reads or
/// writes. Its writer runs on the writer thread of the daemon's log ([`Log`]), and each write is a
/// job that asks only that what it wrote be written ([`Durability::Written`]): the tests hold what
/// the store keeps, and not the disk, so no commit waits for a sync of the journal. It reads
/// through one reader of its own, made as it opens, so that a read waits for no job. Its drop
/// lets the reader go, stops the writer thread and closes the store that the thread gives back,
/// before the home is removed.
struct OnDisk {
    log: Log,
    running: Option<Running>,
    reader: Option<Shared>,
    id: StoreId,
    _home: home::Home,
}

/// The reader of an [`OnDisk`], which each call of `reader` gives again.
#[derive(Clone)]
struct Shared(Arc<SqliteReader>);

/// A new store on SQLite, in a new home of the kit. It opens as the daemon opens its store, in a
/// home that no synced folder holds, with a pause that waits for nothing.
fn sqlite() -> OnDisk {
    let home = home::Home::new("gaps").expect("a home of the kit");
    let made = Draw::given(made_at(), [7; RANDOM_BYTES]);
    let opened = SqliteStore::open(home.folder(), made, &Roots::default(), Pause::none())
        .unwrap_or_else(|why| panic!("a new store opens: {why}"));
    let id = Writer::store(&opened.store);
    let reader = Shared(Arc::new(opened.store.reader()));
    let (log, running) =
        Log::start(opened.store, NonZeroUsize::MIN).expect("the writer thread starts");
    OnDisk {
        log,
        running: Some(running),
        reader: Some(reader),
        id,
        _home: home,
    }
}

impl OnDisk {
    /// Runs a job on the writer thread, and gives its answer once what it wrote is written.
    fn job<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut SqliteStore) -> Result<R, StoreError> + Send + 'static,
    ) -> Result<R, StoreError> {
        let (answer, answered) = mpsc::channel();
        self.log
            .run_as(Durability::Written, job, move |result| {
                answer.send(result).expect("the job waits for its answer");
            })
            .unwrap_or_else(|why| panic!("the writer thread takes a job: {why}"));
        answered
            .recv()
            .expect("the writer thread answers every job")
    }
}

impl Drop for OnDisk {
    /// Lets the reader go, stops the writer thread and closes the store, before the home goes.
    fn drop(&mut self) {
        drop(self.reader.take());
        if let Some(running) = self.running.take() {
            let closed = running.stop().and_then(SqliteStore::close);
            if !std::thread::panicking() {
                closed.expect("the store closes");
            }
        }
    }
}

impl Writer for OnDisk {
    fn store(&self) -> StoreId {
        self.id
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.job(move |store| store.append(batch))
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        let name = name.clone();
        self.job(move |store| store.claim(project, &name, run))
    }
}

impl Blobs for OnDisk {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        self.job(move |store| Ok(store.put(body)))
            .map_err(BlobError::Store)
            .and_then(|put| put)
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        let body = body.clone();
        self.job(move |store| Ok(Blobs::get(store, &body)))
            .map_err(BlobError::Store)
            .and_then(|got| got)
    }
}

impl Store for OnDisk {
    type Reader = Shared;

    fn reader(&self) -> Shared {
        self.reader.clone().expect("the store is open")
    }
}

impl Reader for Shared {
    fn store(&self) -> StoreId {
        self.0.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.0.read(scope, after, limit)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.0.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.0.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.0.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.0.run_named(project, name)
    }
}

/// The configuration of a property test on SQLite: that of `hive_core::strategy::config()`, its
/// seed and its settings, with `cases` cases and not 256. An event costs the store on SQLite a
/// commit of its own, twenty to seventy times what it costs the store in memory on Windows, and a
/// case takes thousands of them: 256 cases would hold a test far past the bound of three minutes
/// of nextest (#164). Each test gives the number that kept it within the bound together with its
/// 256 cases in memory when it ran in one piece, measured on Windows and on Linux: 16 where the
/// cases draw among the samples, which draws each sample in one case at least, as the first test
/// holds, and 8 where they draw the faults of one play.
fn on_disk(cases: u32) -> Config {
    Config { cases, ..config() }
}

/// One part of a property test that runs in parts, each a test of its own. Every part draws all the
/// cases of the configuration, from its fixed seed and so the same ones in the same order, and runs
/// each `of`-th of them, from its own `index` on. So the parts together run every case once.
#[derive(Clone, Copy)]
struct Part {
    index: u32,
    of: u32,
}

impl Part {
    /// Runs a property on the cases of the part and passes over those of the others. Once a case has
    /// failed, the runner looks for a smaller one that fails too, and each case that it then tries
    /// is run, whatever its number.
    fn run<T: Strategy>(
        self,
        cases: Config,
        drawn: &T,
        property: impl Fn(T::Value) -> Result<(), TestCaseError>,
    ) {
        let expected = cases.cases;
        let next = Cell::new(0);
        let failed = Cell::new(false);
        TestRunner::new(cases)
            .run(drawn, |value| {
                let case = next.replace(next.get() + 1);
                if !failed.get() && case % self.of != self.index {
                    return Ok(());
                }
                // A property that panics leaves the mark standing, as one that fails does.
                let before = failed.replace(true);
                property(value)?;
                failed.set(before);
                Ok(())
            })
            .unwrap_or_else(|why| panic!("{why}"));
        assert_eq!(next.get(), expected, "every case is drawn once");
    }
}

/// The parts of a property test, each a test of its own that hands its [`Part`] to the function
/// given. They are listed with their numbers from 0 on: a list that leaves one out does not compile.
macro_rules! parts {
    ($run:ident, $of:literal: $($name:ident = $index:literal),+ $(,)?) => {
        const _: () = {
            let listed: &[usize] = &[$($index),+];
            assert!(listed.len() == $of, "every part is listed");
            let mut at = 0;
            while at < listed.len() {
                assert!(listed[at] == at, "the parts are listed from 0 on");
                at += 1;
            }
        };
        $(
            #[test]
            fn $name() {
                $run(Part { index: $index, of: $of });
            }
        )+
    };
}

/// When a node counts as online in these tests: for the hour after its last report, every node
/// by its reports alone, as the reference reading of the kit reads them.
fn online() -> Online {
    Online {
        after_report: Duration::from_millis(ONLINE_FOR_MS).expect("a duration"),
        here: None,
    }
}

/// The event of a text, where this build reads its kind.
fn read(text: String) -> Option<Event> {
    let raw = RawValue::from_string(text).expect("a text of a log is JSON");
    match ReadEvent::from_text(raw) {
        Ok(ReadEvent::Read(event)) => Some(*event),
        _ => None,
    }
}

/// A play of a sample on the bench, with the hooks and the transcript of every session, by where
/// its texts come from.
struct Play {
    name: &'static str,
    /// Every event of the play, in the order of its log.
    log: Vec<Event>,
    /// What Hive wrote itself.
    hive: Vec<Event>,
    /// What the hooks said, in the order that they said it.
    hooks: Vec<Event>,
    /// What the importer read from the transcripts.
    transcript: Vec<Event>,
    /// For each hook text, whether no text of the transcript has its id: such a text states a
    /// fact that no other source fills.
    lone: Vec<bool>,
    /// What the inputs said of each session whose start in the play names the harness's id.
    seen: BTreeMap<SessionId, Seen>,
    /// The time of the last text of the play, at which the states are read.
    end: Timestamp,
}

impl Play {
    fn of(sample: &'static str) -> Self {
        let scenario = read_file(&format!("{sample}.yaml"))
            .unwrap_or_else(|why| panic!("the scenario {sample} reads: {why:?}"));
        let mut plan = expand(&scenario)
            .unwrap_or_else(|why| panic!("the scenario {sample} expands: {why:?}"));
        for planned in &mut plan.sessions {
            planned.surfaces = Surfaces(vec![Surface::HookHttp, Surface::Transcript]);
        }
        let played = play(&plan).unwrap_or_else(|why| panic!("{sample} plays: {why:?}"));
        let log = without_opened(played.texts.into_iter().filter_map(read).collect());
        let (mut hive, mut hooks, mut transcript) = (Vec::new(), Vec::new(), Vec::new());
        for event in &log {
            match event.source {
                Source::Hive => hive.push(event.clone()),
                Source::Hook => hooks.push(event.clone()),
                Source::TranscriptImport => transcript.push(event.clone()),
                ref other => {
                    panic!("{sample}: the hooks and the transcript say nothing from {other:?}")
                }
            }
        }
        let stated: BTreeSet<EventId> = transcript.iter().map(|event| event.id).collect();
        let lone = hooks
            .iter()
            .map(|event| !stated.contains(&event.id))
            .collect();
        let seen = seen_of(&log);
        let end = log
            .iter()
            .map(|event| event.at)
            .max()
            .unwrap_or_else(made_at);
        Self {
            name: sample,
            log,
            hive,
            hooks,
            transcript,
            lone,
            seen,
            end,
        }
    }

    /// Any plan of faults over the hook texts, and as often a plan that drops no hook text that
    /// the transcript lacks.
    fn faults(&self) -> impl Strategy<Value = Faults> + use<> {
        let lone = self.lone.clone();
        let len = lone.len();
        prop_oneof![
            vec(fault(), len).prop_map(|faults| plan_of(faults.into_iter())),
            vec(fault(), len).prop_map(move |faults| {
                plan_of(faults.into_iter().zip(&lone).map(|(fault, lone)| {
                    if *lone && fault == Fault::Drop {
                        Fault::Pass
                    } else {
                        fault
                    }
                }))
            }),
        ]
    }

    /// The hook texts as the fault proxy delivers them: each taken at its time, after what a stall
    /// lets go by then, and at the end what is still held.
    fn through(&self, faults: Faults) -> Vec<Event> {
        let mut core = Core::new(faults);
        let mut delivered = Vec::new();
        for event in &self.hooks {
            let now_ms = event.at.unix_millis();
            delivered.extend(core.moved(now_ms));
            let text = serde_json::to_vec(event).expect("an event is written as JSON");
            delivered.extend(core.take(Unit(text), now_ms));
        }
        delivered.extend(core.end());
        delivered
            .into_iter()
            .map(|Unit(bytes)| {
                let text = String::from_utf8(bytes).expect("the proxy delivers what it was given");
                read(text).expect("the proxy delivers what it was given")
            })
            .collect()
    }

    /// A daemon that took Hive's texts, then the hook texts that the proxy delivered, in the order
    /// that it delivered them, and then the texts of the transcript.
    fn recovered<S: Store>(&self, store: S, delivered: &[Event]) -> Daemon<S> {
        let mut daemon = Daemon::new(store);
        daemon.take(self.hive.iter().cloned(), &self.seen);
        daemon.take(delivered.iter().cloned(), &self.seen);
        daemon.take(self.transcript.iter().cloned(), &self.seen);
        daemon
    }

    /// The tree and the states after the hook texts that the plan delivers, on a store of `make`,
    /// against the reference: what the whole play shows where the plan dropped nothing that only a
    /// hook states, and what the texts that reached the ingest show otherwise, each taken in the
    /// order of the log. The reference is read on the store in memory, whatever the store under
    /// test: it is the tree of the texts, which no store changes, and the store under test is held
    /// to it.
    fn recovers<S: Store>(
        &self,
        make: &impl Fn() -> S,
        faults: Faults,
        whole: &Shown,
    ) -> Result<(), TestCaseError> {
        let delivered = self.through(faults);
        let after = self.recovered(make(), &delivered).shown(self.end);
        let reached: BTreeSet<EventId> = delivered.iter().map(|event| event.id).collect();
        let kept = self
            .hooks
            .iter()
            .zip(&self.lone)
            .all(|(event, lone)| !lone || reached.contains(&event.id));
        if kept {
            prop_assert_eq!(
                &after,
                whole,
                "{}: a plan that drops nothing that only a hook states leaves the tree and the states of the whole play",
                self.name
            );
        } else {
            let survived: Vec<Event> = self
                .log
                .iter()
                .filter(|event| event.source != Source::Hook || reached.contains(&event.id))
                .cloned()
                .collect();
            let reference = fed(memory(), &survived, &self.seen).shown(self.end);
            prop_assert_eq!(
                &after,
                &reference,
                "{}: the tree and the states of the texts that reached the ingest",
                self.name
            );
        }
        Ok(())
    }
}

impl Play {
    /// Adds a twin of the first worker that a hook started: a worker of the same name, started by
    /// the same session a second later under another id of the harness, of which only the hook
    /// says. Its start follows the start of the worker in the log and among the hook texts. Gives
    /// the ids of the worker and of its twin, and the name of both.
    fn twin_a_worker(&mut self) -> (AgentId, AgentId, String) {
        let at = self
            .hooks
            .iter()
            .position(|event| matches!(&event.data, Data::AgentStarted(started) if started.worker.is_some()))
            .unwrap_or_else(|| panic!("{}: a hook starts a worker", self.name));
        let first = self.hooks[at].clone();
        let Data::AgentStarted(started) = &first.data else {
            unreachable!("the event was found as the start of a worker");
        };
        let worker = started.worker.clone().expect("the start of a worker");
        let harness_id = ExternalId::from_reported(&format!("{}-twin", worker.harness_id.as_str()))
            .expect("an id");
        let id = EventId::derived(&EventKey {
            session: worker.session,
            kind: KindName::of::<agent::Started>(),
            harness_id: harness_id.clone(),
        });
        let twin = AgentId::worker(worker.session, &harness_id);
        let data = agent::Started {
            worker: Some(agent::Worker {
                session: worker.session,
                harness_id,
            }),
            ..started.clone()
        };
        let event = Event::new(EventFields {
            id,
            at: later(first.at, 1000),
            agent: Some(twin),
            data: data.into(),
            ..first.clone().into_fields()
        })
        .expect("the twin keeps the rules of its kind");
        self.hooks.insert(at + 1, event.clone());
        self.lone.insert(at + 1, true);
        let in_log = self
            .log
            .iter()
            .position(|logged| logged.id == first.id)
            .expect("the log holds the hook text");
        self.log.insert(in_log + 1, event);
        let name = started.name.as_str().to_owned();
        (first.agent.expect("a worker's start names it"), twin, name)
    }
}

/// A plan of faults that names each message of the link by its number from 1 on, and leaves out
/// those that pass.
fn plan_of(faults: impl Iterator<Item = Fault>) -> Faults {
    Faults(
        (1..)
            .zip(faults)
            .filter(|(_, fault)| *fault != Fault::Pass)
            .collect(),
    )
}

/// Any fault of one message, a pass as often as the other faults together.
fn fault() -> impl Strategy<Value = Fault> {
    prop_oneof![
        4 => Just(Fault::Pass),
        1 => Just(Fault::Drop),
        1 => (1..3_u8).prop_map(Fault::Repeat),
        1 => (1..6_u8).prop_map(Fault::After),
        1 => (1..120_000_u64).prop_map(Fault::Stall),
    ]
}

/// The events of a play without the starts of the runs and the root agents that Hive writes
/// around sessions started by hand: the ingest opens those itself.
fn without_opened(events: Vec<Event>) -> Vec<Event> {
    let sessions: BTreeSet<SessionId> = events
        .iter()
        .flat_map(|event| [event.session, event.data.key_session()])
        .flatten()
        .collect();
    let runs: BTreeSet<RunId> = sessions
        .iter()
        .map(|session| RunId::derived(*session))
        .collect();
    let agents: BTreeSet<AgentId> = sessions
        .iter()
        .map(|session| AgentId::derived(*session))
        .collect();
    events
        .into_iter()
        .filter(|event| {
            let opened = match &event.data {
                Data::RunStarted(_) => event.run.is_some_and(|run| runs.contains(&run)),
                Data::AgentStarted(_) => event.agent.is_some_and(|agent| agents.contains(&agent)),
                _ => false,
            };
            !(event.source == Source::Hive && opened)
        })
        .collect()
}

/// What the inputs said of each session that a start in the log states the harness's id of: the
/// session and that id, with no folder, so that the ingest records no workspace.
fn seen_of(events: &[Event]) -> BTreeMap<SessionId, Seen> {
    events
        .iter()
        .filter_map(|event| match (&event.data, event.session) {
            (Data::SessionStarted(start), Some(session)) => {
                let harness_id = start.harness_id.clone()?;
                let seen = Seen {
                    session,
                    harness_id,
                    folder: None,
                };
                Some((session, seen))
            }
            _ => None,
        })
        .collect()
}

/// A home, its store, and the tree and the activity that follow the store, as the daemon holds
/// them.
struct Daemon<S> {
    ingest: Ingest,
    store: S,
    tree: Tree,
    activity: Activity,
    reached: (Option<Position>, Option<Position>),
    clock: SimulatedClock,
    entropy: SeededEntropy,
}

impl<S: Store> Daemon<S> {
    fn new(store: S) -> Self {
        let clock = SimulatedClock::new(made_at());
        let entropy = SeededEntropy::new(7);
        let made = || draw(&clock, &entropy).expect("seeded entropy draws");
        let home = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        Self {
            ingest: Ingest::new(home),
            store,
            tree: Tree::default(),
            activity: Activity::default(),
            reached: (None, None),
            clock,
            entropy,
        }
    }

    /// Takes each event as a batch of its own, with what the input said of its session, and
    /// catches the tree and the activity up after each, as the daemon does.
    fn take(&mut self, events: impl IntoIterator<Item = Event>, seen: &BTreeMap<SessionId, Seen>) {
        for event in events {
            let session = event.session.or_else(|| event.data.key_session());
            let given = Given {
                seen: session
                    .and_then(|session| seen.get(&session))
                    .cloned()
                    .into_iter()
                    .collect(),
                events: vec![event],
            };
            let around = Around::bare(&self.clock, &self.entropy);
            self.ingest
                .take_given(given, &self.tree, &mut self.store, &around)
                .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"));
            let reader = self.store.reader();
            self.reached.0 = catch_up(&mut self.tree, &reader, self.reached.0.as_ref())
                .expect("the store reads");
            self.reached.1 = catch_up(&mut self.activity, &reader, self.reached.1.as_ref())
                .expect("the store reads");
        }
    }

    /// The event that the store holds under each id.
    fn held(&self) -> BTreeMap<EventId, Event> {
        let page = self
            .store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("the store reads");
        page.entries
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => match stored.event {
                    ReadEvent::Read(event) => Some((event.id, *event)),
                    ReadEvent::Unread(_) => None,
                },
                Entry::Left { .. } => None,
            })
            .collect()
    }

    /// The state of a session at a time, where the tree holds its start.
    fn state(&self, session: SessionId, at: Timestamp) -> Option<StateAt> {
        self.tree.state(session, &self.activity, at, online())
    }

    /// What the daemon shows: the records of its tree, the states that each session went through
    /// with its state at a time, and the ids of the events that its store holds.
    fn shown(&self, at: Timestamp) -> Shown {
        let records = Records::of(&self.tree);
        let states = records
            .sessions
            .iter()
            .map(|(session, _)| {
                let id = session.id;
                (id, self.tree.states(id, &self.activity), self.state(id, at))
            })
            .collect();
        let held = self.held().into_keys().collect();
        Shown {
            records,
            states,
            held,
        }
    }
}

/// A daemon of a new store that took these events in their order, each as a batch of its own.
fn fed<S: Store>(store: S, events: &[Event], seen: &BTreeMap<SessionId, Seen>) -> Daemon<S> {
    let mut daemon = Daemon::new(store);
    daemon.take(events.iter().cloned(), seen);
    daemon
}

/// The placements that a session ran with, each from its point.
type Placements = Vec<(Option<(Timestamp, Uuid)>, Placement)>;

/// The records of a tree that a test compares: its runs; the agents of each run, each with its
/// start and its end as the contract counts them; and the sessions of each agent, each with the
/// placements that it ran with; all in the orders of the tree.
#[derive(PartialEq, Debug)]
struct Records {
    runs: Vec<Run>,
    agents: Vec<(Agent, Option<Timestamp>, Option<AgentEnd>)>,
    sessions: Vec<(Session, Placements)>,
}

impl Records {
    fn of(tree: &Tree) -> Self {
        let runs: Vec<Run> = tree.runs().into_iter().cloned().collect();
        let agents: Vec<(Agent, Option<Timestamp>, Option<AgentEnd>)> = runs
            .iter()
            .flat_map(|run| tree.agents(run.id))
            .map(|node| {
                let id = node.agent.id;
                (node.agent.clone(), tree.started_at(id), tree.end(id))
            })
            .collect();
        let sessions = agents
            .iter()
            .flat_map(|(agent, _, _)| tree.sessions(agent.id))
            .map(|session| (session.clone(), tree.placements(session.id)))
            .collect();
        Self {
            runs,
            agents,
            sessions,
        }
    }
}

/// What a daemon shows at a time: the records of its tree, for each session the states that it
/// went through and its state at that time, and the ids of the events that its store holds, one
/// event of each id, which a repeat of a text leaves as they were.
#[derive(PartialEq, Debug)]
struct Shown {
    records: Records,
    states: Vec<(SessionId, Vec<StateAt>, Option<StateAt>)>,
    held: Vec<EventId>,
}

/// The checklist's second line: with the fault proxy dropping, repeating and reordering any
/// subset of hook events, the tree after gap recovery equals the reference. A property test, from
/// `hive_core::strategy::config()` on the store in memory and from [`on_disk`] on the store on
/// SQLite: the strategy draws a sample of the kit and a plan of faults for its hook texts, and
/// every sample is drawn in a case on each store. It runs in the parts of the module of its name.
/// `ep-7`, whose size makes one case cost seconds, runs as one case of its own ([`recovers_ep_7`]).
fn recovers_any_sample<S: Store>(make: impl Fn() -> S, cases: Config, part: Part) {
    let plays: Vec<Play> = Sample::ALL
        .iter()
        .filter(|sample| **sample != Sample::Ep7)
        .map(|sample| Play::of(sample.name()))
        .collect();
    let wholes: Vec<Shown> = plays
        .iter()
        .map(|play| fed(memory(), &play.log, &play.seen).shown(play.end))
        .collect();
    let played = RefCell::new(BTreeSet::new());
    let drawn = (0..plays.len())
        .prop_flat_map(|index| (Just(index), plays[index].faults()))
        .prop_map(|(index, faults)| {
            played.borrow_mut().insert(index);
            (index, faults)
        });
    part.run(cases, &drawn, |(index, faults)| {
        plays[index].recovers(&make, faults, &wholes[index])
    });
    assert_eq!(
        played.borrow().len(),
        plays.len(),
        "every sample of the kit is drawn in a case"
    );
}

/// The play of `ep-7` recovers under one plan of faults, drawn from the fixed seed.
fn recovers_ep_7<S: Store>(make: impl Fn() -> S) {
    let ep7 = Play::of(Sample::Ep7.name());
    let whole = fed(memory(), &ep7.log, &ep7.seen).shown(ep7.end);
    let mut runner = TestRunner::new(config());
    let faults = ep7
        .faults()
        .new_tree(&mut runner)
        .expect("a plan of faults draws")
        .current();
    ep7.recovers(&make, faults, &whole)
        .unwrap_or_else(|why| panic!("ep-7: {why}"));
}

mod the_tree_after_gap_recovery_equals_the_reference {
    use super::*;

    #[test]
    fn ep_7_in_memory() {
        recovers_ep_7(memory);
    }

    #[test]
    fn ep_7_on_sqlite() {
        recovers_ep_7(sqlite);
    }

    fn in_memory(part: Part) {
        recovers_any_sample(memory, config(), part);
    }

    parts!(in_memory, 4:
        in_memory_part_one = 0,
        in_memory_part_two = 1,
        in_memory_part_three = 2,
        in_memory_part_four = 3,
    );

    fn on_sqlite(part: Part) {
        recovers_any_sample(sqlite, on_disk(16), part);
    }

    parts!(on_sqlite, 8:
        on_sqlite_part_one = 0,
        on_sqlite_part_two = 1,
        on_sqlite_part_three = 2,
        on_sqlite_part_four = 3,
        on_sqlite_part_five = 4,
        on_sqlite_part_six = 5,
        on_sqlite_part_seven = 6,
        on_sqlite_part_eight = 7,
    );
}

/// The checklist's second line for a log with two workers of one type: the play of `export-214`,
/// with a twin of its worker that a hook started a second after it, recovers the reference tree
/// under any plan of faults, the dropped, repeated and held starts of the two workers among them.
/// The twin takes `<name>-2` in the reference. A property test, from
/// `hive_core::strategy::config()` on the store in memory and from [`on_disk`] on the store on
/// SQLite, in the parts of the module of its name.
fn recovers_two_workers<S: Store>(make: impl Fn() -> S, cases: Config, part: Part) {
    let mut play = Play::of(Sample::Export214.name());
    let (first, twin, name) = play.twin_a_worker();
    let whole = fed(memory(), &play.log, &play.seen).shown(play.end);
    let address = |id: AgentId| {
        whole
            .records
            .agents
            .iter()
            .find(|(agent, _, _)| agent.id == id)
            .map(|(agent, _, _)| agent.name.as_str().to_owned())
    };
    assert_eq!(
        (address(first), address(twin)),
        (Some(name.clone()), Some(format!("{name}-2"))),
        "the worker keeps its name and its twin takes <name>-2"
    );
    part.run(cases, &play.faults(), |faults| {
        play.recovers(&make, faults, &whole)
    });
}

mod the_tree_after_gap_recovery_equals_the_reference_with_two_workers_of_one_type {
    use super::*;

    fn in_memory(part: Part) {
        recovers_two_workers(memory, config(), part);
    }

    parts!(in_memory, 4:
        in_memory_part_one = 0,
        in_memory_part_two = 1,
        in_memory_part_three = 2,
        in_memory_part_four = 3,
    );

    fn on_sqlite(part: Part) {
        recovers_two_workers(sqlite, on_disk(8), part);
    }

    parts!(on_sqlite, 4:
        on_sqlite_part_one = 0,
        on_sqlite_part_two = 1,
        on_sqlite_part_three = 2,
        on_sqlite_part_four = 3,
    );
}

/// A dropped end that only a hook reports leaves the session live, and lost from the moment that
/// its node is silent for the time a node counts as online.
#[test]
fn a_dropped_end_that_only_a_hook_reports_leaves_the_session_live_until_its_node_is_silent() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let play = Play::of(Sample::NightlyImport.name());
        let place = play
            .hooks
            .iter()
            .position(|event| matches!(event.data, Data::SessionEnded(_)))
            .expect("the hooks of nightly-import end its session");
        let end = &play.hooks[place];
        let session = end.session.expect("an end names its session");
        assert!(
            play.lone[place],
            "no other source of nightly-import states the end of its session"
        );
        let number = u64::try_from(place).expect("a place") + 1;
        let delivered = play.through(Faults([(number, Fault::Drop)].into_iter().collect()));
        assert!(
            delivered.iter().all(|event| event.id != end.id),
            "the proxy dropped the end"
        );
        let dropped = play.recovered(make(), &delivered);
        let whole = fed(make(), &play.log, &play.seen);
        let went_through = whole.tree.states(session, &whole.activity);
        let Some((last, before)) = went_through.split_last() else {
            panic!("the session went through states");
        };
        assert_eq!(
            last.state,
            State::Ended,
            "with its end, the session ends: {went_through:?}"
        );
        assert_eq!(
            dropped.tree.states(session, &dropped.activity),
            before,
            "without its end, the session went through the states before it"
        );
        let silent = later(
            dropped
                .activity
                .last_report(end.node)
                .expect("the node of the session reported"),
            ONLINE_FOR_MS,
        );
        let live = before.last().copied();
        assert!(
            live.is_some_and(|live| !matches!(live.state, State::Ended | State::Lost)),
            "the session was live before its end: {went_through:?}"
        );
        for at in [end.at, silent] {
            assert_eq!(
                dropped.state(session, at),
                live,
                "without its end, the session stays in the state before the end while its node counts as online"
            );
        }
        assert_eq!(
            dropped.state(session, later(silent, 1)),
            Some(StateAt {
                state: State::Lost,
                since: silent,
            }),
            "the session is lost from the end of the hour after its node last reported"
        );
        assert_eq!(
            whole.state(session, later(silent, 1)),
            Some(*last),
            "an ended session stays ended"
        );
    }
    case(memory);
    case(sqlite);
}

/// The harness of the sessions that a test of this file starts by hand.
fn harness() -> HarnessName {
    "claude-code".parse().expect("a name")
}

/// A session that the person started by hand, by the harness's id of it, with its events in the
/// run and under the root agent that Hive makes up around it, as the adapter writes them.
struct ByHand {
    harness_id: ExternalId,
    session: SessionId,
}

impl ByHand {
    fn new(harness_id: &str) -> Self {
        let harness_id = ExternalId::from_reported(harness_id).expect("an id");
        let session = SessionId::derived(&harness(), None, &harness_id);
        Self {
            harness_id,
            session,
        }
    }

    /// What the input said of the session: the harness's id of it, and no folder.
    fn seen(&self) -> (SessionId, Seen) {
        let seen = Seen {
            session: self.session,
            harness_id: self.harness_id.clone(),
            folder: None,
        };
        (self.session, seen)
    }

    /// The id of an event of the session of a kind keyed by its occurrence, which every source
    /// that states the occurrence gives it.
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
            run: Some(RunId::derived(self.session)),
            agent: Some(AgentId::derived(self.session)),
            session: Some(self.session),
            turn,
            actor: None,
            data,
        })
        .expect("an event of a session by hand keeps the rules of its kind")
    }

    /// The start of the session, from a source.
    fn start(&self, node: NodeId, second: u64, source: Source) -> Event {
        let data = session::Started {
            harness: harness(),
            workspace: WorkspaceId::derived(node, "/home/dev/src/shopfront"),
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
}

/// The sessions that events name and whose start no source gave are the ones the importer is
/// asked for (`Activity::unstarted`), and they leave the list once the importer's start comes,
/// under the id that the hook would have given it, with which a late hook text is one event.
#[test]
fn the_sessions_that_events_name_without_a_start_are_asked_of_the_importer() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let missed = ByHand::new("5e0a7d21-missed");
        let heard = ByHand::new("9b3f6c08-heard");
        let seen: BTreeMap<SessionId, Seen> = [missed.seen(), heard.seen()].into_iter().collect();
        let mut daemon = Daemon::new(make());
        let node = NodeId::new(time(0), [0x0d; RANDOM_BYTES]);
        daemon.take(
            [
                heard.start(node, 1, Source::Hook),
                heard.turn(node, 2, "prompt-1"),
                missed.turn(node, 3, "prompt-1"),
            ],
            &seen,
        );
        assert_eq!(
            daemon.activity.unstarted(),
            [missed.session],
            "a session whose start the hook missed, and only that one, is asked of the importer"
        );
        assert!(
            !daemon.tree.started(missed.session),
            "the tree holds no start of it"
        );
        daemon.take([missed.start(node, 1, Source::TranscriptImport)], &seen);
        assert_eq!(
            daemon.activity.unstarted(),
            Vec::<SessionId>::new(),
            "the session leaves the list once the importer's start comes"
        );
        assert!(
            daemon.tree.started(missed.session),
            "the tree holds its start"
        );
        let recovered = Records::of(&daemon.tree);
        daemon.take([missed.start(node, 1, Source::Hook)], &seen);
        let starts = daemon
            .held()
            .into_values()
            .filter(|event| {
                event.session == Some(missed.session)
                    && matches!(event.data, Data::SessionStarted(_))
            })
            .count();
        assert_eq!(
            starts, 1,
            "the hook's start that comes late is the importer's start, one event"
        );
        assert_eq!(
            Records::of(&daemon.tree),
            recovered,
            "and the tree stays as the importer's start left it"
        );
    }
    case(memory);
    case(sqlite);
}
