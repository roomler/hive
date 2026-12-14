//! Every golden log gives its expected tree, state by state.
//!
//! The texts of each golden log of the kit, the seed log of its mock among them, go through the
//! ingest into a store in memory up to each checkpoint, and the tree and the activity follow. At
//! each checkpoint, the runs, the agents and the sessions of the tree, the generation and the
//! placement of each session, its state, since when, and what it waits for, at the time of the
//! checkpoint and with a node online for the hour that the bench states, are those of the views of
//! the checkpoint.
//!
//! A text that this build does not read is no event that an adapter can give the ingest: it goes
//! to the store as it is, at its place in the log, as a text that another build wrote does.
//!
//! A log says no input that its events came from, so the replay gives the ingest no `Seen`. No
//! input names a folder of the home's node, and the ingest records no workspace: it records one
//! only for a folder that a `Seen` names. No golden log holds the record of a workspace either, so
//! each placement shows the workspace that it names, as the views of the kit do.
//!
//! The views of the seed log give each of its sessions the model and the account that it runs
//! with, and no event of the seed log says them. The replay gives a report of them right after the
//! start of each session, as the kit's own test of its reference reading does
//! (`the_standing_of_the_seed_log_is_its_views_at_every_checkpoint`), and adds nothing to the
//! logs of the kit, whose events say all that their views show.

use core::num::NonZeroUsize;
use std::collections::BTreeMap;
use std::path::PathBuf;

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::{
    Data, Event, EventFields, EventId, KindName, ReadEvent, ReportKey, Source, agent, needs,
    permission, run, session, turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::needs::{NeedsYouId, NeedsYouKind, RaisedItem, RaisedItemFields};
use hive_core::placement::PlacementFields;
use hive_core::spine::{EndCause, Hosting, Run, Shape, Trigger, TurnEndCause};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{
    Entry, MemoryStore, Position, Reader, Scope, Store, StoreId, Writer, catch_up,
};
use hive_store::ingest::{Around, Given, Home, Ingest};
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Idle, Online, State, StateAt};
use hive_testkit::golden::format::{Checkpoint, GoldenLog, Views};
use hive_testkit::golden::samples::Sample;
use serde_json::Value;
use serde_json::value::RawValue;

/// Where a difference between the tree and the views is mended.
const TREE: &str = "crates/hive-store/src/projections/tree/mod.rs";

/// Where a difference between a state and the views is mended.
const STATES: &str = "Tree::states in crates/hive-store/src/projections/tree/mod.rs, and the fold of crates/hive-store/src/projections/tree/activity.rs";

/// How long a node counts as online after its last report: the hour that the bench of the kit
/// states, which the kit keeps to itself.
const ONLINE_MS: u64 = 3_600_000;

/// When a node counts as online in a replay: for the hour after its last report, and no node is
/// the daemon's, as the reference reading of the kit has it.
fn online() -> Online {
    Online {
        after_report: Duration::from_millis(ONLINE_MS).expect("a duration"),
        here: None,
    }
}

/// The folders of the golden logs of the kit, the seed log of its mock server among them.
fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs of the kit reads")
        .map(|entry| entry.expect("an entry of the folder of the logs").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders.push(hive_testkit::mock_api::seed::folder());
    folders
}

/// The event of a text, where this build reads it as one.
fn read(text: &str) -> Option<Event> {
    let raw: Box<RawValue> = serde_json::from_str(text).ok()?;
    match ReadEvent::from_text(raw).ok()? {
        ReadEvent::Read(event) => Some(*event),
        ReadEvent::Unread(_) => None,
    }
}

/// A home whose ingest writes to a store in memory, with the tree and the activity that follow
/// the store, as the daemon holds them.
struct Replay {
    ingest: Ingest,
    store: MemoryStore,
    tree: Tree,
    activity: Activity,
    reached: [Option<Position>; 2],
    clock: SimulatedClock,
    entropy: SeededEntropy,
}

impl Replay {
    /// A replay into the home of a node and a person, with a project of its own for a folder
    /// that no project declares.
    fn new(node: NodeId, person: PersonId) -> Self {
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let clock = SimulatedClock::new(at);
        let entropy = SeededEntropy::new(9);
        let unfiled = draw(&clock, &entropy)
            .expect("seeded entropy draws")
            .id(ProjectId::new);
        let home = Home {
            node,
            person,
            unfiled,
        };
        Self {
            ingest: Ingest::new(home),
            store: MemoryStore::new(StoreId::new(Draw::given(at, [7; RANDOM_BYTES]))),
            tree: Tree::default(),
            activity: Activity::default(),
            reached: [None, None],
            clock,
            entropy,
        }
    }

    /// A replay into the home of a golden log.
    fn of(log: &GoldenLog) -> Self {
        let installation = &log.views.installation;
        Self::new(installation.node, installation.person)
    }

    /// Gives texts of a log in its order: each stretch of texts that read as events to the ingest
    /// as one observation, and each text that this build does not read to the store as it is.
    fn take(&mut self, texts: &[String]) {
        let mut events = Vec::new();
        for text in texts {
            match read(text) {
                Some(event) => events.push(event),
                None => {
                    self.give(std::mem::take(&mut events));
                    self.store
                        .append(vec![text.clone()])
                        .expect("the store in memory appends");
                    self.follow();
                }
            }
        }
        self.give(events);
    }

    /// Gives events to the ingest as one observation, with no `Seen`, and has the tree and the
    /// activity follow.
    fn give(&mut self, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }
        let around = Around::bare(&self.clock, &self.entropy);
        self.ingest
            .take_given(Given::from(events), &self.tree, &mut self.store, &around)
            .unwrap_or_else(|why| panic!("the ingest took no batch: {why:?}"));
        self.follow();
    }

    /// Has the tree and the activity catch up with the store, each on its own, as the daemon has
    /// them.
    fn follow(&mut self) {
        let reader = self.store.reader();
        self.reached[0] = catch_up(&mut self.tree, &reader, self.reached[0].as_ref())
            .expect("the store in memory reads");
        self.reached[1] = catch_up(&mut self.activity, &reader, self.reached[1].as_ref())
            .expect("the store in memory reads");
    }
}

/// The records of a workspace among texts.
fn records(texts: &[String]) -> usize {
    texts
        .iter()
        .filter_map(|text| read(text))
        .filter(|event| matches!(event.data, Data::WorkspaceRecorded(_)))
        .count()
}

/// The texts that a store holds, in the order of its log.
fn texts_of(store: &MemoryStore) -> Vec<String> {
    let page = store
        .reader()
        .read(&Scope::All, None, NonZeroUsize::MAX)
        .expect("the store in memory reads");
    page.entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Event(stored) => Some(stored.text.get().to_owned()),
            Entry::Left { .. } => None,
        })
        .collect()
}

/// What the views show of a state: the state and what an idle session waits for, by the names of
/// the contract.
fn shown(state: State) -> (&'static str, Option<&'static str>) {
    match state {
        State::Starting => ("starting", None),
        State::Running => ("running", None),
        State::Idle(Idle::Person) => ("idle", Some("person")),
        State::Idle(Idle::Unknown) => ("idle", Some("unknown")),
        State::Waiting => ("waiting", None),
        State::Compacting => ("compacting", None),
        State::Ended => ("ended", None),
        State::Lost => ("lost", None),
    }
}

/// What the tree and the views say of an agent: its id, its parent, its name, how it is hosted,
/// and its end as the contract counts it.
type AgentRow = (
    AgentId,
    Option<AgentId>,
    String,
    Hosting,
    Option<hive_core::spine::AgentEnd>,
);

/// The agents of a run in the order of the tree as the API gives it: each parent before its
/// children, and siblings in the order of the list of agents.
fn agents_of(views: &Views, run: RunId) -> Vec<AgentRow> {
    let of_run: Vec<_> = views
        .agents
        .iter()
        .filter(|view| view.agent.run == run)
        .collect();
    let mut rows = Vec::new();
    let mut stack: Vec<_> = of_run
        .iter()
        .rev()
        .filter(|view| view.agent.parent.is_none())
        .collect();
    while let Some(view) = stack.pop() {
        let agent = &view.agent;
        rows.push((
            agent.id,
            agent.parent,
            agent.name.to_string(),
            agent.hosting,
            agent.end.clone(),
        ));
        stack.extend(
            of_run
                .iter()
                .rev()
                .filter(|child| child.agent.parent == Some(agent.id)),
        );
    }
    rows
}

/// Holds the tree and the activity of a replay to the views of a checkpoint.
fn check(name: &str, checkpoint: &Checkpoint, replay: &Replay) {
    let (tree, activity, views) = (&replay.tree, &replay.activity, &checkpoint.views);
    let place = format!("{name} after {} events", checkpoint.after);

    let mut runs: Vec<&Run> = tree.runs();
    runs.sort_by_key(|run| run.id);
    let mut expected: Vec<&Run> = views.runs.iter().map(|view| &view.run).collect();
    expected.sort_by_key(|run| run.id);
    assert_eq!(runs, expected, "the runs of {place}: {TREE}");

    for view in &views.runs {
        let run = view.run.id;
        let agents: Vec<AgentRow> = tree
            .agents(run)
            .iter()
            .map(|node| {
                let agent = &node.agent;
                (
                    agent.id,
                    agent.parent,
                    agent.name.to_string(),
                    agent.hosting,
                    tree.end(agent.id),
                )
            })
            .collect();
        assert_eq!(
            agents,
            agents_of(views, run),
            "the agents of the run {run} of {place}, in their order: {TREE}"
        );
    }

    let mut sessions = 0;
    for view in &views.agents {
        sessions += tree.sessions(view.agent.id).len();
    }
    assert_eq!(
        sessions,
        views.sessions.len(),
        "the number of sessions of {place}: {TREE}"
    );
    for view in &views.sessions {
        let id = view.session.id;
        let record = tree
            .sessions(view.session.agent)
            .into_iter()
            .find(|session| session.id == id);
        assert_eq!(
            record,
            Some(&view.session),
            "the session {id} of {place}, with its generation and its placement: {TREE}"
        );
        assert_eq!(
            tree.placements(id).last().map(|(_, placement)| placement),
            Some(&view.session.placement),
            "the last placement that the session {id} of {place} ran with: Tree::placements in {TREE}"
        );
        let state = tree
            .state(id, activity, checkpoint.at, online())
            .unwrap_or_else(|| panic!("the session {id} of {place} has no state"));
        let json =
            |value: Result<Value, serde_json::Error>| value.expect("a value of the views is JSON");
        let (state_name, idle_for) = shown(state.state);
        assert_eq!(
            (
                Value::from(state_name),
                idle_for.map(Value::from),
                state.since
            ),
            (
                json(serde_json::to_value(view.state)),
                view.idle_for.map(|idle| json(serde_json::to_value(idle))),
                view.since
            ),
            "the state of the session {id} of {place}: {STATES}"
        );
    }
}

/// What the seed's views say of each of its sessions and no event of the seed log says: the model
/// and the account that it runs with, as a report of the source of its start, at the time of its
/// start, by the position of the start in the log. The kit's test of its reference reading writes
/// the same reports.
fn seed_reports(log: &GoldenLog) -> BTreeMap<usize, String> {
    let end = log
        .views
        .checkpoints
        .last()
        .expect("the seed log has a checkpoint");
    let mut reports = BTreeMap::new();
    for (at, text) in log.texts.iter().enumerate() {
        let Some(event) = read(text) else {
            continue;
        };
        let (Data::SessionStarted(_), Some(session)) = (&event.data, event.session) else {
            continue;
        };
        let view = end
            .views
            .sessions
            .iter()
            .find(|view| view.session.id == session)
            .unwrap_or_else(|| panic!("the seed's views show the session {session}"));
        let (model, account) = match &*view.session.placement {
            PlacementFields::Chosen { model, account, .. } => (Some(model), account.as_ref()),
            PlacementFields::Observed { model, account, .. } => (model.as_ref(), account.as_ref()),
        };
        let data = session::Reported {
            about: event.id,
            on: session::ReportOn::Started {
                model: model.cloned(),
                effort: None,
                account: account.cloned(),
                derived_from: None,
            },
        };
        let kind = KindName::try_from("session.reported".to_owned()).expect("a kind");
        let report = Event::new(EventFields {
            id: EventId::reported(&ReportKey {
                about: event.id,
                kind,
                source: event.source.clone(),
            }),
            at: event.at,
            node: event.node,
            source: event.source.clone(),
            run: event.run,
            agent: event.agent,
            session: event.session,
            turn: None,
            actor: None,
            data: data.into(),
        })
        .unwrap_or_else(|why| panic!("the report keeps every rule: {why}"));
        reports.insert(
            at,
            serde_json::to_string(&report).expect("an event is written as JSON"),
        );
    }
    reports
}

/// The replay layer of the ticket.
#[test]
fn every_golden_log_gives_its_expected_tree_state_by_state() {
    let seed = hive_testkit::mock_api::seed::folder();
    for folder in folders() {
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let name = folder.display().to_string();
        assert_eq!(
            records(&log.texts),
            0,
            "{name} holds the record of a workspace: the tree shows a placement in the workspace that shows its place (Tree::placements), and the reading of the kit knows no record"
        );
        let reports = if folder == seed {
            seed_reports(&log)
        } else {
            BTreeMap::new()
        };
        let mut replay = Replay::of(&log);
        let mut taken = 0;
        for checkpoint in &log.views.checkpoints {
            let after = checkpoint.after as usize;
            let mut texts = Vec::new();
            for (at, text) in log.texts.iter().enumerate().take(after).skip(taken) {
                texts.push(text.clone());
                texts.extend(reports.get(&at).cloned());
            }
            replay.take(&texts);
            taken = after;
            check(&name, checkpoint, &replay);
        }
    }
}

/// The texts of a log of tests, as `hive-core` writes its events, with the run and the root agent
/// of each session that Hive started.
struct Log {
    node: NodeId,
    person: PersonId,
    made: u8,
    events: Vec<Event>,
}

impl Log {
    fn new() -> Self {
        Self {
            node: NodeId::new(time(0), random(1, 1)),
            person: PersonId::new(time(0), random(5, 1)),
            made: 0,
            events: Vec::new(),
        }
    }

    /// An event at a second of the tests, from a source, of a session, in a turn of its own where
    /// its kind is in one, or at the level of the installation where no session is given.
    fn push(
        &mut self,
        second: u64,
        source: Source,
        session: Option<u8>,
        actor: Option<Actor>,
        data: Data,
    ) {
        self.made += 1;
        let at = time(second);
        let in_turn = matches!(
            data,
            Data::TurnStarted(_)
                | Data::TurnEnded(_)
                | Data::PermissionRequested(_)
                | Data::PermissionDecided(_)
        );
        let event = Event::new(EventFields {
            id: EventId::new(at, random(7, self.made)),
            at,
            node: self.node,
            source,
            run: session.map(run_id),
            agent: session.map(agent_id),
            session: session.map(session_id),
            turn: in_turn.then(|| TurnId::new(at, random(9, self.made))),
            actor,
            data,
        })
        .expect("the event keeps the rules of its kind");
        self.events.push(event);
    }

    /// A session that Hive started, in a run of its own under a root agent of its own.
    fn started(&mut self, second: u64, number: u8) {
        let data = run::Started {
            project: ProjectId::new(time(0), random(6, 1)),
            name: format!("run-{number}").parse().expect("a name"),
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
        let event = Event::new(EventFields {
            id: EventId::new(time(second), random(10, number)),
            at: time(second),
            node: self.node,
            source: Source::Hive,
            run: Some(run_id(number)),
            agent: None,
            session: None,
            turn: None,
            actor: Some(person),
            data: data.into(),
        })
        .expect("the start of a run keeps its rules");
        self.events.push(event);
        let data = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "coordinator".parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        let event = Event::new(EventFields {
            id: EventId::new(time(second), random(11, number)),
            at: time(second),
            node: self.node,
            source: Source::Hive,
            run: Some(run_id(number)),
            agent: Some(agent_id(number)),
            session: None,
            turn: None,
            actor: None,
            data: data.into(),
        })
        .expect("the start of an agent keeps its rules");
        self.events.push(event);
        let data = session::Started {
            harness: "claude-code".parse().expect("a name"),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            harness_id: None,
        };
        self.push(second, Source::Hive, Some(number), None, data.into());
    }

    /// An event of a session from the hook.
    fn hook(&mut self, second: u64, number: u8, data: Data) {
        self.push(second, Source::Hook, Some(number), None, data);
    }

    /// The answer of the person to an item, which Hive writes.
    fn answered(&mut self, second: u64, item: u8) {
        let data = needs::Answered {
            item: item_id(item),
            choice: None,
            text: Some(body()),
        };
        let person = Actor::Person {
            person: self.person,
        };
        self.push(second, Source::Hive, None, Some(person), data.into());
    }
}

fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let since = Duration::from_millis(second * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

fn run_id(number: u8) -> RunId {
    RunId::new(time(0), random(2, number))
}

fn agent_id(number: u8) -> AgentId {
    AgentId::new(time(0), random(3, number))
}

fn session_id(number: u8) -> SessionId {
    SessionId::new(time(0), random(4, number))
}

fn item_id(number: u8) -> NeedsYouId {
    NeedsYouId::new(time(0), random(12, number))
}

fn body() -> BodyRef {
    BodyRef::try_from(format!("sha256:{}", "ef".repeat(32))).expect("a body")
}

fn turn_started() -> Data {
    turn::Started { harness_id: None }.into()
}

fn turn_finished() -> Data {
    turn::Ended {
        cause: TurnEndCause::Finished {},
    }
    .into()
}

fn requested() -> Data {
    permission::Requested {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("an id"),
        class: None,
    }
    .into()
}

fn decided() -> Data {
    permission::Decided {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("an id"),
        verdict: PermissionVerdict::Allow,
    }
    .into()
}

fn question(item: u8) -> Data {
    RaisedItem::new(RaisedItemFields {
        id: item_id(item),
        kind: NeedsYouKind::Question {},
        question: body(),
        options: Vec::new(),
        recommended: None,
        deadline: None,
    })
    .expect("an item of the test")
    .into()
}

fn ended() -> Data {
    session::Ended {
        cause: EndCause::Closed {},
        harness_id: None,
    }
    .into()
}

fn resumed() -> Data {
    session::Resumed {
        rotation: None,
        placement: None,
    }
    .into()
}

/// Events of one session at one time move its state in the order of their kinds, as every golden
/// log holds them, whatever order they come in: in the state of the tree, and in the fold of the
/// activity, where every end moves the state.
#[test]
fn events_of_one_time_move_a_state_in_the_order_of_their_kinds() {
    let mut log = Log::new();
    // Of each pair at the second 10, the first by its kind moves the state first; in the other
    // order, the state would end otherwise.
    let pairs: [(u8, State); 6] = [
        (1, State::Waiting),
        (2, State::Waiting),
        (3, State::Waiting),
        (4, State::Idle(Idle::Person)),
        (5, State::Ended),
        (6, State::Idle(Idle::Unknown)),
    ];
    for (number, _) in pairs {
        log.started(0, number);
        log.hook(1, number, turn_started());
    }
    // A decision where the session runs moves nothing, and the request that comes with it waits.
    log.hook(10, 1, requested());
    log.hook(10, 1, decided());
    // An answer to one question, and another question raised at its time.
    log.hook(5, 2, question(1));
    log.hook(10, 2, question(2));
    log.answered(10, 1);
    // A request in the turn that starts at its time.
    log.hook(
        9,
        3,
        turn::Ended {
            cause: TurnEndCause::Interrupted {},
        }
        .into(),
    );
    log.hook(10, 3, requested());
    log.hook(10, 3, turn_started());
    // A question raised in the turn that ends at its time.
    log.hook(10, 4, turn_finished());
    log.hook(10, 4, question(3));
    // A turn that ends with its session.
    log.hook(10, 5, ended());
    log.hook(10, 5, turn_finished());
    // A resume at the time of the end.
    log.hook(10, 6, resumed());
    log.hook(10, 6, ended());

    let as_given = log.events.clone();
    let mut swapped = log.events.clone();
    swapped.reverse();
    for (order, events) in [("as given", as_given), ("reversed", swapped)] {
        let mut replay = Replay::new(log.node, log.person);
        for event in events {
            replay.give(vec![event]);
        }
        for (number, state) in pairs {
            let expected = StateAt {
                state,
                since: time(10),
            };
            assert_eq!(
                replay
                    .tree
                    .state(session_id(number), &replay.activity, time(10), online()),
                Some(expected),
                "the state of the session {number}, its events {order}: {STATES}"
            );
            assert_eq!(
                replay.activity.moved(session_id(number)),
                Some(expected),
                "the fold of the session {number}, its events {order}: Activity::moved and activity::rank in crates/hive-store/src/projections/tree/activity.rs"
            );
        }
    }
}

/// A golden log that is whole passes the ingest unchanged. It opens no run, since every run of a
/// whole log starts in it. It records no workspace, since the replay gives no `Seen`, so that no
/// input names a folder of the home's node. And it keeps every text as it came, the door open.
#[test]
fn a_whole_log_passes_the_ingest_unchanged() {
    for folder in folders() {
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let mut replay = Replay::of(&log);
        replay.take(&log.texts);
        assert_eq!(
            records(&texts_of(&replay.store)),
            0,
            "the ingest recorded a workspace of {} that no `Seen` named: the record in Ingest::take_given, crates/hive-store/src/ingest/mod.rs",
            folder.display()
        );
        let mut expected = MemoryStore::new(StoreId::new(Draw::given(
            Timestamp::from_unix_millis(0).expect("a time"),
            [7; RANDOM_BYTES],
        )));
        expected
            .append(log.texts.clone())
            .expect("the store in memory appends");
        assert_eq!(
            texts_of(&replay.store),
            texts_of(&expected),
            "the store that the ingest wrote {} to holds what a store that took the log holds, with no run opened: Ingest::take_given in crates/hive-store/src/ingest/mod.rs",
            folder.display()
        );
    }
}

/// The checklist's fourth line: prints the tree of each sample run of the kit at its end, its
/// runs, agents, sessions, generations and states, for a reviewer to hold to the picture on the
/// page that the head of its scenario names.
#[test]
#[ignore = "prints the trees of the sample runs for the reviewer of the fourth line of the checklist"]
fn print_the_tree_of_each_sample_run() {
    for sample in Sample::ALL {
        let log = sample
            .read()
            .unwrap_or_else(|why| panic!("the sample {} reads: {why}", sample.name()));
        let at = log
            .views
            .checkpoints
            .last()
            .map(|checkpoint| checkpoint.at)
            .unwrap_or_else(|| panic!("the sample {} has a checkpoint", sample.name()));
        let mut replay = Replay::of(&log);
        replay.take(&log.texts);
        let tree = &replay.tree;
        println!("{} at {at}", sample.name());
        for run in tree.runs() {
            let end = run.end.as_ref().map_or_else(String::new, |end| {
                format!(", ended {:?} at {}", end.outcome, end.at)
            });
            println!(
                "  run {} ({}), started at {}{end}",
                run.name, run.id, run.started_at
            );
            for node in tree.agents(run.id) {
                let mut depth = 0;
                let mut parent = node.agent.parent;
                while let Some(above) = parent.and_then(|id| tree.agent(id)) {
                    depth += 1;
                    parent = above.agent.parent;
                    if depth > 64 {
                        break;
                    }
                }
                let indent = "  ".repeat(depth + 2);
                println!(
                    "{indent}agent {} ({:?}), {}",
                    node.agent.name, node.agent.hosting, node.agent.id
                );
                for session in tree.sessions(node.agent.id) {
                    let state = tree
                        .state(session.id, &replay.activity, at, online())
                        .map_or_else(String::new, |state| {
                            format!("{:?} since {}", state.state, state.since)
                        });
                    println!(
                        "{indent}  generation {}: session {}, {state}",
                        session.generation.get(),
                        session.id
                    );
                }
            }
        }
        println!();
    }
}
