//! Many sources, one log: the same fact from two sources is one event, and late or repeated
//! arrivals change nothing.
//!
//! The logs come from the bench of the test kit (`hive_testkit::runner::bench`), which plays a
//! sample's scenario through the fake harness and the adapter of its dialect. A test sets the
//! surfaces of every session of the plan before it plays, so that one play gives the events of
//! the hooks, of telemetry and of the transcript at once. The texts of a log go through the ingest
//! into a store in memory, one event to a batch with what the input said of its session, as the
//! daemon takes them, and the tree follows. What the input said names no folder, so the ingest
//! records no workspace: it adds to a log only the starts of the runs and the root agents that it
//! opens, and the tests that compare what the store holds with the log hold that.
//!
//! The log of one source alone is Hive's texts and the texts of that source in the play of every
//! surface. A play of one surface alone gives the same texts, kind by kind and time by time, but
//! where the hooks are not among its surfaces the bench gives Hive's workers and sessions other
//! ids than in the play of every surface, and no tree of such a play could be held to the tree of
//! every surface.
//!
//! A source alone is complete for the records and the fields of the tree that its log states:
//! the runs and their root agents always, the workers whose starts it holds, the ends that it
//! holds, the lineages of the sessions whose starts it holds, and the model, the effort and the
//! account of those that its reports state. The comparison of a source alone takes the tree of
//! every source to those parts.
//!
//! A test that holds a store is a function of the store that it is given, `case`, which its
//! `#[test]` calls once for each store: the store in memory, and the store of block B08 once it
//! joins.

use std::collections::{BTreeMap, BTreeSet};

use core::num::NonZeroUsize;

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::event::session::{self, Derivation, DerivedHow, ReportOn};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Keying, KindName, ReadEvent, ReportKey, Source,
};
use hive_core::id::{
    AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId,
    WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::placement::{AccountRef, DialSetting, Placement, PlacementFields};
use hive_core::spine::{
    Agent, AgentEnd, AgentFields, Generation, RotationCause, Run, Session, SessionEnd,
};
use hive_core::strategy::config;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Entry, MemoryStore, Position, Reader, Scope, Store, StoreId, catch_up};
use hive_store::ingest::{Around, Given, Home, Ingest, Seen};
use hive_store::projections::tree::Tree;
use hive_testkit::fake::engine::{Surface, Surfaces};
use hive_testkit::runner::bench::play;
use hive_testkit::scenario::expand::{Plan, expand};
use hive_testkit::scenario::read::read_file;
use proptest::collection::vec;
use proptest::prelude::{Just, Strategy, prop_assert_eq};
use proptest::sample::subsequence;
use proptest::test_runner::{TestCaseError, TestRunner};
use serde_json::value::RawValue;
use uuid::Uuid;

/// The time at which the home of a test is made, before any sample starts.
fn made_at() -> Timestamp {
    Timestamp::from_unix_millis(1_893_484_800_000).expect("a time")
}

/// A new store in memory.
fn memory() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(made_at(), [7; RANDOM_BYTES])))
}

/// The plan of a sample of the kit, by the name of its scenario.
fn plan(sample: &str) -> Plan {
    let scenario = read_file(&format!("{sample}.yaml"))
        .unwrap_or_else(|why| panic!("the scenario {sample} reads: {why:?}"));
    expand(&scenario).unwrap_or_else(|why| panic!("the scenario {sample} expands: {why:?}"))
}

/// The events of a play of the plan on the bench, with these surfaces for every session, in the
/// order of the log. The text of a kind that no build knows, which the bench writes once, is left
/// out: no adapter gives the ingest an event that this build does not read.
fn played(plan: &Plan, surfaces: &[Surface]) -> Vec<Event> {
    let mut plan = plan.clone();
    for planned in &mut plan.sessions {
        planned.surfaces = Surfaces(surfaces.to_vec());
    }
    let log = play(&plan).unwrap_or_else(|why| panic!("the plan plays on the bench: {why:?}"));
    log.texts
        .into_iter()
        .filter_map(|text| {
            let raw = RawValue::from_string(text).expect("a text of a golden log is JSON");
            match ReadEvent::from_text(raw) {
                Ok(ReadEvent::Read(event)) => Some(*event),
                _ => None,
            }
        })
        .collect()
}

/// Whether an event is one of the starts that the ingest opens around the sessions of a log: from
/// Hive, the start of the run or of the root agent of a session started by hand.
fn opened_around(events: &[Event]) -> impl Fn(&Event) -> bool + use<> {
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
    move |event| {
        event.source == Source::Hive
            && match &event.data {
                Data::RunStarted(_) => event.run.is_some_and(|run| runs.contains(&run)),
                Data::AgentStarted(_) => event.agent.is_some_and(|agent| agents.contains(&agent)),
                _ => false,
            }
    }
}

/// The events of a play without the starts of the runs and the root agents that Hive writes
/// around sessions started by hand: the ingest opens those itself.
fn without_opened(events: Vec<Event>) -> Vec<Event> {
    let opened = opened_around(&events);
    events.into_iter().filter(|event| !opened(event)).collect()
}

/// The events that the store holds and the log did not give: what the ingest added to it. No
/// `Seen` of this file names a folder, so the ingest records no workspace, and what it adds are
/// the starts that it opens ([`opened_around`]).
fn added<S: Store>(daemon: &Daemon<S>, log: &[Event]) -> Vec<Event> {
    let given: BTreeSet<EventId> = log.iter().map(|event| event.id).collect();
    daemon
        .held()
        .into_values()
        .filter(|event| !given.contains(&event.id))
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
                Some((
                    session,
                    Seen {
                        session,
                        harness_id,
                        folder: None,
                    },
                ))
            }
            _ => None,
        })
        .collect()
}

/// A home, its store and the tree that follows the store, as the daemon holds them.
struct Daemon<S> {
    home: Home,
    ingest: Ingest,
    store: S,
    tree: Tree,
    reached: Option<Position>,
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
            home,
            ingest: Ingest::new(home),
            store,
            tree: Tree::default(),
            reached: None,
            clock,
            entropy,
        }
    }

    /// Takes each event as a batch of its own, with what the input said of its session, and
    /// catches the tree up after each, as the daemon does.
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
            self.reached = catch_up(&mut self.tree, &self.store.reader(), self.reached.as_ref())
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
}

/// A daemon of a new store that took these events in their order.
fn fed<S: Store>(store: S, events: &[Event], seen: &BTreeMap<SessionId, Seen>) -> Daemon<S> {
    let mut daemon = Daemon::new(store);
    daemon.take(events.iter().cloned(), seen);
    daemon
}

/// Whether the id of an event is the one that its key derives, so that every source that states
/// the fact gives it.
fn keyed(event: &Event) -> bool {
    event.data.keying() != Keying::Unkeyed && event.id.is_derived()
}

/// The checklist's first line: the twelve hours of `ep-7`, played with the hooks, telemetry and
/// the transcript at once, give the tree that each source alone gives, in the parts that its log
/// states, and the store counts no difference.
#[test]
fn the_twelve_hour_sample_through_every_source_gives_the_tree_of_each_source_alone() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let plan = plan("ep-7");
        let every = [Surface::HookHttp, Surface::Telemetry, Surface::Transcript];
        let all = without_opened(played(&plan, &every));
        let seen = seen_of(&all);
        let whole = fed(make(), &all, &seen);
        let counts = whole.store.reader().counts().expect("the store reads");
        assert_eq!(counts.differing, 0, "every surface: {counts:?}");
        let opened = opened_around(&all);
        assert!(
            added(&whole, &all).iter().all(&opened),
            "every surface: the ingest adds only the starts that it opens"
        );
        let unkeyed =
            |daemon: &Daemon<S>| daemon.held().values().filter(|event| !keyed(event)).count();
        let records = Records::of(&whole.tree);
        for surface in every {
            let alone: Vec<Event> = all
                .iter()
                .filter(|event| event.source == Source::Hive || event.source == surface.source())
                .cloned()
                .collect();
            assert!(
                alone.len() < all.len(),
                "{surface:?}: the play of every surface holds texts of other sources"
            );
            let daemon = fed(make(), &alone, &seen);
            let counts = daemon.store.reader().counts().expect("the store reads");
            assert_eq!(counts.differing, 0, "{surface:?} alone: {counts:?}");
            assert!(
                added(&daemon, &alone).iter().all(&opened),
                "{surface:?} alone: the ingest adds only the starts that it opens"
            );
            let stated = Stated::of(&alone);
            let own = Records::of(&daemon.tree);
            if surface == Surface::HookHttp {
                assert!(
                    unkeyed(&whole) <= unkeyed(&daemon),
                    "the sources beside the hooks add no event that no key keeps out"
                );
                assert_eq!(own, records, "the hooks alone give the whole tree");
            }
            assert_eq!(own.runs, records.runs, "{surface:?} alone: the runs");
            assert_eq!(
                stated.agents(&own),
                stated.agents(&records),
                "{surface:?} alone: the agents"
            );
            assert_eq!(
                stated.sessions(&own),
                stated.sessions(&records),
                "{surface:?} alone: the sessions"
            );
        }
    }
    case(memory);
}

/// The placements that a session ran with, each from its point ([`Tree::placements`]).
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

/// What a log states of the records of the tree beyond its runs and their root agents: the agents
/// whose starts and ends it holds, and of the sessions whose starts it holds, the ends, the
/// lineages, and the model, the effort and the account that a report on the start states.
#[derive(Default)]
struct Stated {
    agents: BTreeSet<AgentId>,
    agent_ends: BTreeSet<AgentId>,
    sessions: BTreeSet<SessionId>,
    ends: BTreeSet<SessionId>,
    lineages: BTreeSet<SessionId>,
    models: BTreeSet<SessionId>,
    efforts: BTreeSet<SessionId>,
    accounts: BTreeSet<SessionId>,
}

impl Stated {
    fn of(events: &[Event]) -> Self {
        let mut stated = Self::default();
        for event in events {
            match &event.data {
                Data::AgentStarted(_) => stated.agents.extend(event.agent),
                Data::AgentFinished(_) => stated.agent_ends.extend(event.agent),
                Data::SessionStarted(_) => stated.sessions.extend(event.session),
                Data::SessionEnded(_) => stated.ends.extend(event.session),
                Data::SessionLaunched(_) => stated.lineages.extend(event.session),
                Data::SessionReported(report) => {
                    let ReportOn::Started {
                        model,
                        effort,
                        account,
                        derived_from,
                    } = &report.on;
                    for (states, facts) in [
                        (model.is_some(), &mut stated.models),
                        (effort.is_some(), &mut stated.efforts),
                        (account.is_some(), &mut stated.accounts),
                        (derived_from.is_some(), &mut stated.lineages),
                    ] {
                        if states {
                            facts.extend(event.session);
                        }
                    }
                }
                _ => {}
            }
        }
        stated
    }

    /// The agents of the records that this log states: every root agent, and each worker whose
    /// start it holds, with its end where it holds that.
    fn agents(&self, records: &Records) -> Vec<AgentFields> {
        records
            .agents
            .iter()
            .map(|(agent, _, _)| agent)
            .filter(|agent| agent.parent.is_none() || self.agents.contains(&agent.id))
            .map(|agent| {
                let mut fields = agent.clone().into_fields();
                if !self.agent_ends.contains(&fields.id) {
                    fields.end = None;
                }
                fields
            })
            .collect()
    }

    /// The sessions of the records whose starts this log holds, with the facts that it states.
    fn sessions(&self, records: &Records) -> Vec<StatedSession> {
        records
            .sessions
            .iter()
            .map(|(session, _)| session)
            .filter(|session| self.sessions.contains(&session.id))
            .map(|session| {
                let id = session.id;
                let stated = |facts: &BTreeSet<SessionId>| facts.contains(&id);
                let (model, effort, account) = match &*session.placement {
                    PlacementFields::Observed {
                        model,
                        effort,
                        account,
                        ..
                    } => (
                        model.clone().filter(|_| stated(&self.models)),
                        effort.clone().filter(|_| stated(&self.efforts)),
                        account.clone().filter(|_| stated(&self.accounts)),
                    ),
                    PlacementFields::Chosen {
                        model,
                        effort,
                        account,
                        ..
                    } => (Some(model.clone()), effort.clone(), account.clone()),
                };
                StatedSession {
                    id,
                    lineage: stated(&self.lineages)
                        .then(|| (session.agent, session.generation, session.rotation)),
                    model,
                    effort,
                    account,
                    harness_id: session.harness_id.clone(),
                    started_at: session.started_at,
                    end: session.end.clone().filter(|_| stated(&self.ends)),
                }
            })
            .collect()
    }
}

/// A session as a log that states some of its facts shows it: what the log does not state is
/// left out.
#[derive(PartialEq, Debug)]
struct StatedSession {
    id: SessionId,
    lineage: Option<(AgentId, Generation, Option<RotationCause>)>,
    model: Option<DialSetting>,
    effort: Option<DialSetting>,
    account: Option<AccountRef>,
    harness_id: Option<ExternalId>,
    started_at: Timestamp,
    end: Option<SessionEnd>,
}

/// The places in a log of `len` texts of an order of arrival: each text once and some of them
/// again, in a drawn order.
fn arrivals(len: usize) -> impl Strategy<Value = Vec<usize>> {
    vec(0..len, 0..=len / 4).prop_flat_map(move |again| {
        let mut places: Vec<usize> = (0..len).collect();
        places.extend(again);
        Just(places).prop_shuffle()
    })
}

/// The samples that the properties play: small enough that a case costs little, and between them
/// a run that a schedule started and ended, the prompt cache, a compaction, the reports on the
/// starts and the end of a session.
const SMALL: [&str; 2] = ["nightly-import", "cache"];

/// The texts of a log in any order, any of them repeated, give the store the same events under the
/// same ids, and the tree the same records, and a text that comes again differs in nothing from
/// its first time. A property test, from `hive_core::strategy::config()`.
#[test]
fn the_log_does_not_depend_on_the_order_or_the_repetition_of_arrivals() {
    fn case<S: Store>(make: impl Fn() -> S) {
        for sample in SMALL {
            let log = without_opened(played(&plan(sample), Surface::ALL));
            let seen = seen_of(&log);
            let in_order = fed(make(), &log, &seen);
            assert!(
                added(&in_order, &log).iter().all(opened_around(&log)),
                "{sample}: the ingest adds only the starts that it opens"
            );
            let (held, records) = (in_order.held(), Records::of(&in_order.tree));
            TestRunner::new(config())
                .run(&arrivals(log.len()), |order| {
                    let drawn: Vec<Event> = order.iter().map(|place| log[*place].clone()).collect();
                    let daemon = fed(make(), &drawn, &seen);
                    let counts = daemon.store.reader().counts().expect("the store reads");
                    prop_assert_eq!(
                        counts.differing,
                        0,
                        "{}: what comes again is what came the first time",
                        sample
                    );
                    prop_assert_eq!(
                        &daemon.held(),
                        &held,
                        "{}: the store holds the events of the log in its order",
                        sample
                    );
                    prop_assert_eq!(
                        &Records::of(&daemon.tree),
                        &records,
                        "{}: the tree holds the records of the log in its order",
                        sample
                    );
                    Ok(())
                })
                .unwrap_or_else(|why| panic!("{sample}: {why}"));
        }
    }
    case(memory);
}

/// What an event states of its fact, which every source that states the fact states alike: each
/// field but its source.
fn fact(event: &Event) -> EventFields {
    EventFields {
        source: Source::Hive,
        ..event.clone().into_fields()
    }
}

/// A play of any set of surfaces gives each keyed event that it states under the id that the play
/// of every surface gives it, stating the same: each field but its source. A property test, from
/// `hive_core::strategy::config()`.
#[test]
fn any_set_of_sources_that_states_a_fact_gives_the_same_event() {
    fn case<S: Store>(make: impl Fn() -> S) {
        for sample in SMALL {
            let plan = plan(sample);
            let every = without_opened(played(&plan, Surface::ALL));
            let whole = fed(make(), &every, &seen_of(&every)).held();
            let sets = subsequence(Surface::ALL.to_vec(), 1..=Surface::ALL.len());
            TestRunner::new(config())
                .run(&sets, |surfaces| {
                    let some = without_opened(played(&plan, &surfaces));
                    let held = fed(make(), &some, &seen_of(&some)).held();
                    for (id, event) in held.iter().filter(|(_, event)| keyed(event)) {
                        let Some(stated) = whole.get(id) else {
                            return Err(TestCaseError::fail(format!(
                                "{sample}, {surfaces:?}: a keyed event that every surface together does not state: {event:?}"
                            )));
                        };
                        prop_assert_eq!(
                            fact(event),
                            fact(stated),
                            "{}, {:?}: one fact, as every surface together states it",
                            sample,
                            &surfaces
                        );
                    }
                    Ok(())
                })
                .unwrap_or_else(|why| panic!("{sample}: {why}"));
        }
    }
    case(memory);
}

/// The harness of the sessions that a test of this file starts by hand.
fn harness() -> HarnessName {
    "claude-code".parse().expect("a name")
}

/// A time of the tests: a second after the home was made.
fn time(second: u64) -> Timestamp {
    let since = Duration::from_millis(second * 1000).expect("a duration");
    made_at().checked_add(since).expect("a time")
}

/// A session that the person started by hand, by the harness's id of it. Its events stand in the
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

    /// The id of the start of the session, which every source that states the start gives it.
    fn start_id(&self) -> EventId {
        EventId::derived(&EventKey {
            session: self.session,
            kind: KindName::of::<session::Started>(),
            harness_id: self.harness_id.clone(),
        })
    }

    /// An event of the session, from a source, at a second of the tests.
    fn event(&self, node: NodeId, second: u64, source: Source, id: EventId, data: Data) -> Event {
        Event::new(EventFields {
            id,
            at: time(second),
            node,
            source,
            run: Some(RunId::derived(self.session)),
            agent: Some(AgentId::derived(self.session)),
            session: Some(self.session),
            turn: None,
            actor: None,
            data,
        })
        .expect("an event of a session by hand keeps the rules of its kind")
    }

    /// The start of the session, as the hook writes it.
    fn start(&self, node: NodeId, second: u64) -> Event {
        let data = session::Started {
            harness: harness(),
            workspace: WorkspaceId::derived(node, "/home/dev/src/shopfront"),
            harness_id: Some(self.harness_id.clone()),
        };
        self.event(node, second, Source::Hook, self.start_id(), data.into())
    }

    /// The report of a source on the start of the session.
    fn report(&self, node: NodeId, second: u64, source: Source, on: ReportOn) -> Event {
        let about = self.start_id();
        let id = EventId::reported(&ReportKey {
            about,
            kind: KindName::of::<session::Reported>(),
            source: source.clone(),
        });
        let data = session::Reported { about, on };
        self.event(node, second, source, id, data.into())
    }
}

/// Every order of the places of `len` items.
fn every_order(len: usize) -> Vec<Vec<usize>> {
    if len == 0 {
        return vec![Vec::new()];
    }
    every_order(len - 1)
        .into_iter()
        .flat_map(|order| {
            (0..len).map(move |place| {
                let mut order = order.clone();
                order.insert(place, len - 1);
                order
            })
        })
        .collect()
}

/// A report fills what the keyed event leaves out: the tree takes the model, the effort, the
/// account and the lineage of a session from the reports by the precedence it states, whichever
/// source came first.
#[test]
fn the_richer_source_fills_the_fields_whatever_came_first() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let earlier = ByHand::new("7c1e9a40-earlier");
        let later = ByHand::new("b2d85f13-later");
        let seen: BTreeMap<SessionId, Seen> = [earlier.seen(), later.seen()].into_iter().collect();
        let dial = |text: &str| DialSetting::from_reported(text).expect("a setting");
        let account = AccountRef::Listed {
            account: AccountId::new(time(0), [0xac; RANDOM_BYTES]),
        };
        let root = AgentId::derived(earlier.session);
        let mut records: Option<Records> = None;
        for order in every_order(4) {
            let mut daemon = Daemon::new(make());
            let node = daemon.home.node;
            // Telemetry states the model and the effort. The transcript states the account, the
            // lineage and a model of its own, at an earlier time than telemetry's report: the
            // store's order of sources puts telemetry first all the same.
            let events = [
                earlier.start(node, 1),
                later.start(node, 10),
                later.report(
                    node,
                    30,
                    Source::Telemetry,
                    ReportOn::Started {
                        model: Some(dial("model-told")),
                        effort: Some(dial("high")),
                        account: None,
                        derived_from: None,
                    },
                ),
                later.report(
                    node,
                    20,
                    Source::TranscriptImport,
                    ReportOn::Started {
                        model: Some(dial("model-read")),
                        effort: None,
                        account: Some(account.clone()),
                        derived_from: Some(vec![Derivation {
                            how: DerivedHow::Resumed,
                            session: earlier.harness_id.clone(),
                        }]),
                    },
                ),
            ];
            daemon.take(order.iter().map(|place| events[*place].clone()), &seen);
            let tree = &daemon.tree;
            assert_eq!(
                tree.continues(later.session),
                Some(earlier.session),
                "{order:?}: the lineage of the transcript's report joins the session to the one it resumed"
            );
            assert_eq!(
                tree.run_and_agent(later.session),
                Some((RunId::derived(earlier.session), root)),
                "{order:?}: the resumed session stands in the run and under the agent of the session it continues"
            );
            let generations: Vec<(SessionId, AgentId, u32)> = tree
                .sessions(root)
                .iter()
                .map(|session| (session.id, session.agent, session.generation.get()))
                .collect();
            assert_eq!(
                generations,
                [(earlier.session, root, 1), (later.session, root, 2)],
                "{order:?}: the resumed session is the next generation of the agent"
            );
            let placements = tree.placements(later.session);
            let [(None, placement)] = placements.as_slice() else {
                panic!(
                    "{order:?}: the session ran with one placement, the one observed at its start: {placements:?}"
                );
            };
            let PlacementFields::Observed {
                model,
                effort,
                account: on,
                ..
            } = &**placement
            else {
                panic!("{order:?}: a session started by hand has an observed placement");
            };
            assert_eq!(
                (model.as_ref(), effort.as_ref(), on.as_ref()),
                (
                    Some(&dial("model-told")),
                    Some(&dial("high")),
                    Some(&account)
                ),
                "{order:?}: each field from the first report that states it, by the store's order of sources: telemetry's model before the transcript's, and no source that is silent on a field blanks it"
            );
            let now = Records::of(tree);
            match &records {
                None => records = Some(now),
                Some(first) => assert_eq!(&now, first, "{order:?}: the tree of every order is one"),
            }
        }
    }
    case(memory);
}
