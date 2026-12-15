//! Runs of sessions that the person started by hand, written as `hive-core` writes their events
//! (after `crates/hive-store/tests/lineage.rs`): a session resumed by hand, which the tree absorbs
//! into the run that it continues, and many runs that end, which the passes take a few at a time.

use core::cell::Cell;
use core::num::NonZeroUsize;
use std::collections::BTreeMap;

use hive_analyse::detectors::index::Index;
use hive_analyse::detectors::reliability::{LostSessions, Rotations};
use hive_analyse::detectors::{Detector, all};
use hive_analyse::findings::analysed::Analysed;
use hive_analyse::findings::pass::{self, Followed, MOST_PER_TICK};
use hive_analyse::findings::write;
use hive_analyse::norms::{GENERATIONS, MOST_MEASURED_PER_TICK, Measured, NormKey, Norms, Place};
use hive_core::actor::Actor;
use hive_core::clock::Draw;
use hive_core::event::session::{Derivation, DerivedHow, ReportOn};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, KindName, ReportKey, Source, agent, model_request,
    run, session,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::name::{HarnessName, RunName};
use hive_core::spine::{EndCause, Hosting, RunOutcome, Shape, Trigger};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{
    Counts, Difference, MemoryReader, Page, Position, ReadError, Reader, Scope, Store as _,
    StoreError, StoreId, Stored,
};
use hive_store::projections::cost::day::Zone;
use hive_store::projections::cost::spine::Spine;
use uuid::Uuid;

use super::world::{every_log, facts, folded, folded_log, passed, rebuilt, stored};

/// A time of the log: a second after its start.
fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    start
        .checked_add(Duration::from_millis(second * 1000).expect("a duration"))
        .expect("a time")
}

/// The random bytes of a made id: a kind of id, then a number.
fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

/// The run, the agent and the session of a session started by hand.
#[derive(Clone, Copy)]
struct Ids {
    run: RunId,
    agent: AgentId,
    session: SessionId,
}

/// The texts of a log, as `hive-core` writes its events.
struct Log {
    here: NodeId,
    person: PersonId,
    project: ProjectId,
    harness: HarnessName,
    made: u8,
    /// The id of the start of each session, which a report names.
    starts: BTreeMap<SessionId, EventId>,
    texts: Vec<String>,
}

impl Log {
    fn new() -> Self {
        Self {
            here: NodeId::new(time(0), random(1, 1)),
            person: PersonId::new(time(0), random(5, 1)),
            project: ProjectId::new(time(0), random(6, 1)),
            harness: "claude-code".parse().expect("a name"),
            made: 0,
            starts: BTreeMap::new(),
            texts: Vec::new(),
        }
    }

    /// An event of the log, with the id that its kind derives where it derives one.
    fn push(
        &mut self,
        source: Source,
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
            node: self.here,
            source,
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
        if let Data::SessionReported(report) = &fields.data {
            fields.id = EventId::reported(&ReportKey {
                about: report.about,
                kind: KindName::of::<session::Reported>(),
                source: fields.source.clone(),
            });
        }
        if let (Data::SessionStarted(_), Some(session)) = (&fields.data, fields.session) {
            self.starts.insert(session, fields.id);
        }
        let event = Event::new(fields).expect("the event keeps the rules of its kind");
        self.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
    }

    /// A session started by hand under the id that its harness gave it, in the run and under the
    /// root agent that the ingest opens around it.
    fn by_hand(&mut self, second: u64, harness_id: &str) -> Ids {
        let id = ExternalId::from_reported(harness_id).expect("an id");
        let session = SessionId::derived(&self.harness, None, &id);
        let ids = Ids {
            run: RunId::derived(session),
            agent: AgentId::derived(session),
            session,
        };
        let started = run::Started {
            project: self.project,
            name: format!("session-{harness_id}").parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: self.person,
        };
        let person = Some(Actor::Person {
            person: self.person,
        });
        self.push(
            Source::Hive,
            second,
            (ids.run, None, None),
            person,
            started.into(),
        );
        let agent = agent::Started {
            parent: None,
            step: None,
            template: None,
            name: "root".parse().expect("a name"),
            role: None,
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        };
        self.push(
            Source::Hive,
            second,
            (ids.run, Some(ids.agent), None),
            None,
            agent.into(),
        );
        let start = session::Started {
            harness: self.harness.clone(),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            harness_id: Some(id),
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push(Source::Hive, second, tree, None, start.into());
        ids
    }

    /// The hook's report that a session resumes the session of another id of its harness.
    fn resumes(&mut self, second: u64, ids: Ids, of: &str) {
        let about = *self
            .starts
            .get(&ids.session)
            .expect("the start comes first");
        let on = ReportOn::Started {
            model: None,
            effort: None,
            account: None,
            derived_from: Some(vec![Derivation {
                how: DerivedHow::Resumed,
                session: ExternalId::from_reported(of).expect("an id"),
            }]),
        };
        let data = session::Reported { about, on };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push(Source::Hook, second, tree, None, data.into());
    }

    /// The end of a session, from a source.
    fn end(&mut self, second: u64, ids: Ids, cause: EndCause, source: Source) {
        let data = session::Ended {
            cause,
            harness_id: None,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push(source, second, tree, None, data.into());
    }

    /// A retry of a request of a session.
    fn retried(&mut self, second: u64, ids: Ids, attempt: u32) {
        let data = model_request::Retried {
            harness_id: None,
            attempt: attempt.try_into().expect("an attempt"),
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push(Source::Hook, second, tree, None, data.into());
    }

    /// The close of a run by the ingest.
    fn run_ended(&mut self, second: u64, run: RunId) {
        let data = run::Ended {
            outcome: RunOutcome::Closed,
        };
        self.push(Source::Hive, second, (run, None, None), None, data.into());
    }
}

/// A session that the person resumed by hand joins the run of the session that it resumes, and
/// the tree, cost and time count it there: the index of that run holds its events too. So its
/// start is cited, its retries are read, and its loss is a finding that rests on its events and
/// is not dropped as broken.
#[test]
fn the_index_of_a_run_holds_the_events_of_a_session_resumed_into_it() {
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    log.end(60, first, EndCause::Closed {}, Source::Hook);
    let second = log.by_hand(600, "second");
    log.resumes(601, second, "first");
    log.retried(610, second, 2);
    log.retried(620, second, 2);
    log.retried(630, second, 2);
    log.end(900, second, EndCause::Lost {}, Source::Hive);
    log.run_ended(900 + 3600, second.run);

    let folded = folded(&log.texts, Zone::utc());
    let runs = folded.runs();
    assert_eq!(runs.len(), 1, "the resumed run is absorbed");
    let run = runs[0].clone();
    assert_eq!(run.id, first.run);
    assert_eq!(folded.tree.sessions(first.agent).len(), 2);
    let index = folded.index(&run);
    assert_eq!(index.of_kind("session.started").count(), 2, "both starts");
    assert_eq!(
        index.of_kind("model_request.retried").count(),
        3,
        "the retries of the resumed session"
    );
    let norms = Norms::none();
    let lost = LostSessions.detect(&facts(&folded, &run, &norms, &index));
    assert_eq!(lost.len(), 1, "{lost:#?}");
    assert_eq!(lost[0].session, Some(second.session));
    assert_eq!(lost[0].events.len(), 2, "its start and its end lost");
    let pass = passed(&folded, &run);
    assert_eq!(pass.broken, [], "no finding is broken: {pass:#?}");
    let found: Vec<&str> = pass.found.iter().map(|found| found.detector).collect();
    assert_eq!(found, ["lost-sessions", "retries"]);
}

/// A session that the person resumed by hand is a later generation of its agent with no
/// rotation: three of them are no rotations.
#[test]
fn a_session_resumed_by_hand_is_no_rotation() {
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    log.end(60, first, EndCause::Closed {}, Source::Hook);
    let mut before = "first".to_owned();
    for (n, name) in ["second", "third", "fourth"].into_iter().enumerate() {
        let second = 600 * (n as u64 + 1);
        let resumed = log.by_hand(second, name);
        log.resumes(second + 1, resumed, &before);
        log.end(second + 60, resumed, EndCause::Closed {}, Source::Hook);
        before = name.to_owned();
    }

    let folded = folded(&log.texts, Zone::utc());
    let runs = folded.runs();
    assert_eq!(runs.len(), 1, "the resumed runs are absorbed");
    let run = runs[0].clone();
    assert_eq!(
        folded.tree.sessions(first.agent).len(),
        4,
        "four generations"
    );
    let index = folded.index(&run);
    let norms = Norms::none();
    let found = Rotations.detect(&facts(&folded, &run, &norms, &index));
    assert_eq!(found, [], "three resumes by hand are no rotations");
}

/// The runs that are due to a pass are taken the oldest end first, [`MOST_PER_TICK`] at most at
/// once, so the first tick after the pass is wired takes the backlog over many ticks.
#[test]
fn the_runs_due_are_the_oldest_ends_first_a_few_at_a_time() {
    let mut log = Log::new();
    let names: Vec<String> = (0..MOST_PER_TICK + 3).map(|n| format!("s{n}")).collect();
    let mut ended: Vec<RunId> = Vec::new();
    // The runs end in the other order from their starts: the last started ends first.
    let count = names.len() as u64;
    for (n, name) in names.iter().enumerate() {
        let ids = log.by_hand(n as u64 * 60, name);
        let end = 10_000 + (count - n as u64) * 60;
        log.end(end - 3600, ids, EndCause::Closed {}, Source::Hook);
        log.run_ended(end, ids.run);
        ended.push(ids.run);
    }
    ended.reverse();

    let folded = folded(&log.texts, Zone::utc());
    let mut analysed = Analysed::default();
    let first = pass::due(&folded.tree, &analysed);
    assert_eq!(first, ended[..MOST_PER_TICK], "the oldest ends, a few");
    let mut texts = log.texts.clone();
    for (n, run) in first.iter().enumerate() {
        let at = time(20_000);
        let made = Draw::given(at, random(9, n as u8));
        let took = Duration::from_millis(10).expect("a duration");
        let marker = write::marker(*run, at, log.here, made, took).expect("a marker");
        texts.push(serde_json::to_string(&marker).expect("an event is JSON"));
    }
    analysed = rebuilt(analysed, &stored(&texts));
    assert_eq!(
        pass::due(&folded.tree, &analysed),
        ended[MOST_PER_TICK..],
        "the next tick takes the rest"
    );
}

/// A reader of a store that counts the calls made of it.
struct Counted {
    reader: MemoryReader,
    calls: Cell<usize>,
}

impl Counted {
    fn new(reader: MemoryReader) -> Self {
        Self {
            reader,
            calls: Cell::new(0),
        }
    }

    /// One more call.
    fn call(&self) {
        self.calls.set(self.calls.get() + 1);
    }
}

impl Reader for Counted {
    fn store(&self) -> StoreId {
        self.call();
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.call();
        self.reader.read(scope, after, limit)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.call();
        self.reader.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.call();
        self.reader.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.call();
        self.reader.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.call();
        self.reader.run_named(project, name)
    }
}

/// After a restart the norms of a run measure the earlier runs of its project again, a few in a
/// tick and the oldest end first, and hold no norm while they lack one: the pass of the run waits
/// for the tick in which they stand on every run before it, and reads nothing of the store while it
/// waits.
#[test]
fn the_norms_measure_a_few_earlier_runs_in_a_tick_the_oldest_first() {
    let mut log = Log::new();
    let earlier = MOST_MEASURED_PER_TICK + 3;
    let mut ended: Vec<RunId> = Vec::new();
    // The earlier runs end in the other order from their starts: the last started ends first.
    for n in 0..earlier {
        let ids = log.by_hand(n as u64 * 60, &format!("s{n}"));
        let end = 10_000 + (earlier - n) as u64 * 60;
        log.end(end - 3600, ids, EndCause::Closed {}, Source::Hook);
        log.run_ended(end, ids.run);
        ended.push(ids.run);
    }
    ended.reverse();
    let last = log.by_hand(earlier as u64 * 60, "last");
    log.end(20_000 - 3600, last, EndCause::Closed {}, Source::Hook);
    log.run_ended(20_000, last.run);

    let folded = folded(&log.texts, Zone::utc());
    let spine = Spine::of(&folded.tree);
    let run = folded.tree.run(last.run).expect("the last run").clone();
    let until = time(20_000);
    assert_eq!(
        run.end.as_ref().map(|end| end.at),
        Some(until),
        "the last run ended, so its pass needs no index for its time"
    );
    let generations = NormKey {
        step: None,
        place: Place::Coordinator,
        measure: GENERATIONS,
    };
    let followed = Followed {
        tree: &folded.tree,
        activity: &folded.activity,
        decisions: &folded.decisions,
        cost: &folded.cost,
        time: &folded.time,
        accounts: &[],
        shadow: None,
        given: None,
    };

    // A restart: nothing kept. The first tick measures the oldest ends, a few.
    let mut measured = Measured::default();
    let norms = Norms::for_run(
        &spine,
        &folded.cost,
        &folded.time,
        &run,
        until,
        &mut measured,
    );
    assert_eq!(norms.lacking(), 3, "three runs are left for a later tick");
    assert_eq!(
        norms.norm(&generations),
        None,
        "no norm from a part of the runs"
    );
    let kept: Vec<RunId> = ended
        .iter()
        .copied()
        .filter(|run| measured.of(*run).is_some())
        .collect();
    assert_eq!(kept, ended[..MOST_MEASURED_PER_TICK], "the oldest ends");
    // The same tick measures no more, and the pass of the run waits, with no read of the store.
    let counted = Counted::new(folded.store.reader());
    let waits = pass::analyse(&run, &followed, &mut measured, &counted).expect("the store reads");
    assert!(waits.is_none(), "the pass waits for a later tick");
    assert_eq!(counted.calls.get(), 0, "a waiting run reads nothing");
    assert_eq!(measured.runs(), MOST_MEASURED_PER_TICK);

    // The next tick measures the rest, and the norms stand on every run before.
    measured.tick();
    let norms = Norms::for_run(
        &spine,
        &folded.cost,
        &folded.time,
        &run,
        until,
        &mut measured,
    );
    assert_eq!(norms.lacking(), 0);
    assert_eq!(measured.budget(), MOST_MEASURED_PER_TICK - 3);
    assert_eq!(
        norms.norm(&generations).map(|norm| norm.runs),
        Some(earlier as u32)
    );
    let counted = Counted::new(folded.store.reader());
    assert!(
        pass::analyse(&run, &followed, &mut measured, &counted)
            .expect("the store reads")
            .is_some(),
        "the pass is made"
    );
    assert!(
        counted.calls.get() > 0,
        "the pass that is made reads the index"
    );
}

/// A detector finds nothing that it cannot show: on every log, with an index that holds no event of
/// the run, as for a run whose events the index does not reach, no detector gives a finding that
/// rests on no event, which the pass would count as broken. A finding that cites requests, which
/// the projection of cost holds, still stands. With the index of the run, the detectors find what
/// their cases state.
#[test]
fn no_detector_finds_what_the_index_cannot_show() {
    let mut shown = 0;
    for log in every_log() {
        let folded = folded_log(&log.log());
        let mut measured = Measured::default();
        for run in folded.runs() {
            for (read, index) in [(false, Index::default()), (true, folded.index(&run))] {
                measured.tick();
                let at = hive_analyse::detectors::facts::at(&run, &index);
                let norms = Norms::for_run(
                    &Spine::of(&folded.tree),
                    &folded.cost,
                    &folded.time,
                    &run,
                    at,
                    &mut measured,
                );
                let passed = pass::run(&facts(&folded, &run, &norms, &index), &all(), &|_| true);
                assert_eq!(passed.broken, [], "{}: {}", log.name(), run.id);
                if read {
                    shown += passed.found.len();
                }
            }
        }
    }
    assert!(
        shown > 20,
        "the detectors find what their cases state: {shown}"
    );
}
