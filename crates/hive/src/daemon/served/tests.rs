//! The tests of the commands of a served resource and of the writer of the parts. The route of the
//! findings stands in for the route of a command, as the server of phase 1 serves every resource of
//! phase 1: the test hands it to its `Serve` in place of the server
//! (`Hub::serving_in_place_of_the_server`), and the machinery does not look at its method.

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::Poll;

use hive_adapter::{Adapter as _, Input};
use hive_api::contract::command::Accepted;
use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::error::ErrorCode;
use hive_api::contract::resource::Resource;
use hive_api::server::read::Keep;
use hive_api::server::{Answer, Asking, refuse};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_core::event::{EventId, Source};
use hive_core::id::{AgentId, ExternalId, RANDOM_BYTES, SessionId};
use hive_core::place::System;
use hive_core::strategy::examples;
use hive_core::time::Timestamp;
use hive_store::blobs::clean::Clean;
use hive_store::contract::MemoryStore;
use hive_store::contract::{
    Appended, Blobs as _, Entry, Passed, Position, Projection, Reads, Scope, Store, StoreError,
    StoreId, Stored,
};
use hive_store::sqlite::Durability;
use hive_testkit::mock_api::golden::GoldenLog;
use sha2::{Digest as _, Sha256};

use super::{
    Command, Decided, Deciding, Flight, Found, Job, Judges, Ledger, Members, OverStore, Own,
    Reading, Reply, Sent, Serving, Through, Underway, Working, Write, Writing, step,
};
use crate::daemon::hub::testing::{Cutting, DROPPED, Hubbed, NOT_COMMITTED, Noted, hub_with};
use crate::daemon::hub::{Hub, NotWritten, Request, Served};
use crate::daemon::keep::testing::Holding;
use crate::daemon::keep::{InMemory, QUEUE_OF_JOBS};
use crate::daemon::parts::Serve;
use crate::daemon::sources::Deadline;

/// The path of the route that stands in for a command.
const ROUTE: &str = "/v1/findings";

/// The id of a command, a UUID of version 7.
const ID: &str = "019af463-8f9b-7001-8203-040506070809";

/// What the job of the test's command does.
#[derive(Clone, Copy)]
enum Does {
    /// Appends its text and records the command with it.
    Write,
    /// Refuses the command, and writes nothing.
    Refuse,
    /// Fails, as a store that fails.
    Fail,
    /// Counts the events of the writer's own copy, and appends its text.
    Count,
}

/// The served resource of a test: each request is a command whose job does `does`.
struct Commands {
    does: Does,
    texts: Arc<Mutex<Vec<String>>>,
    ran: Arc<AtomicUsize>,
    actors: Arc<Mutex<Vec<Option<Actor>>>>,
    counts: Arc<Mutex<Vec<usize>>>,
    own: Arc<Mutex<Own<Count>>>,
}

/// A projection that counts the events of the log.
#[derive(Default)]
struct Count(usize);

impl Projection for Count {
    fn name(&self) -> &'static str {
        "count"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, _event: &Stored) {
        self.0 += 1;
    }

    fn reset(&mut self) {
        self.0 = 0;
    }
}

/// The answer of a test with `status`, which a client tells by its status and its body.
fn answer(status: u16) -> Answer {
    Answer {
        status,
        headers: Vec::new(),
        body: status.to_string().into_bytes(),
    }
}

/// The id of the event of `text`.
fn event_of(text: &str) -> EventId {
    let value: serde_json::Value = serde_json::from_str(text).expect("an event is JSON");
    serde_json::from_value(value["id"].clone()).expect("an event has an id")
}

/// Appends `text` on the writer, and gives the record of the command with it.
fn record(writing: &mut dyn Writing, text: String) -> Result<Decided, StoreError> {
    let event = event_of(&text);
    match writing.writer().append(vec![text])?.first() {
        Some(Appended::New(at)) => Ok(Decided::Recorded { event, at: *at }),
        other => Err(StoreError::new(format!("the text was not new: {other:?}"))),
    }
}

impl Serve for Commands {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Findings]
    }

    fn answer(&self, _asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        lock(&self.actors).push(serving.actor.cloned());
        let (does, ran) = (self.does, Arc::clone(&self.ran));
        let (texts, counts, own) = (
            Arc::clone(&self.texts),
            Arc::clone(&self.counts),
            Arc::clone(&self.own),
        );
        Reply::Command(Command::new(
            move |writing| {
                ran.fetch_add(1, Ordering::SeqCst);
                let next = || lock(&texts).remove(0);
                match does {
                    Does::Write => record(writing, next()),
                    Does::Refuse => Ok(Decided::Refused(answer(422))),
                    Does::Fail => Err(StoreError::new("the store of the test fails")),
                    Does::Count => {
                        let seen = lock(&own).caught_up(writing)?.0;
                        lock(&counts).push(seen);
                        record(writing, next())
                    }
                }
            },
            answer(409),
        ))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The texts of the golden log of a permission.
fn golden() -> Vec<String> {
    GoldenLog::read(&hive_testkit::golden::logs().join("permission"))
        .unwrap_or_else(|why| panic!("{why}"))
        .texts
}

/// A hub of a test that serves the findings with commands that do `does`, the texts that the jobs
/// append, and the served resource's handles.
struct Test {
    hubbed: Hubbed,
    ran: Arc<AtomicUsize>,
    actors: Arc<Mutex<Vec<Option<Actor>>>>,
    counts: Arc<Mutex<Vec<usize>>>,
}

fn serving(does: Does, texts: Vec<String>) -> Test {
    test_of(does, texts, true)
}

/// A hub of a test whose `Serve` names the findings but is not handed them in place of the server.
fn beside(does: Does, texts: Vec<String>) -> Test {
    test_of(does, texts, false)
}

fn test_of(does: Does, texts: Vec<String>, handed: bool) -> Test {
    let mut hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let (ran, actors, counts) = (Arc::default(), Arc::default(), Arc::default());
    let commands = Box::new(Commands {
        does,
        texts: Arc::new(Mutex::new(texts)),
        ran: Arc::clone(&ran),
        actors: Arc::clone(&actors),
        counts: Arc::clone(&counts),
        own: Arc::default(),
    });
    if handed {
        hubbed.hub.serving_in_place_of_the_server(commands);
    } else {
        hubbed.hub.serving_resource(commands);
    }
    Test {
        hubbed,
        ran,
        actors,
        counts,
    }
}

impl Test {
    /// The answer to the command of the route with the id `id`, where one is given, and `body`.
    fn command(&mut self, id: Option<&str>, body: &[u8]) -> Answer {
        let token = self.hubbed.token.clone();
        let more: Vec<(&str, &str)> = id.map(|id| ("Hive-Command", id)).into_iter().collect();
        self.hubbed.ask("GET", ROUTE, &token, &more, body)
    }

    fn ran(&self) -> usize {
        self.ran.load(Ordering::SeqCst)
    }
}

fn accepted(answer: &Answer) -> Accepted {
    assert_eq!(
        answer.status,
        202,
        "{}",
        String::from_utf8_lossy(&answer.body)
    );
    serde_json::from_slice(&answer.body).expect("an accepted command reads")
}

#[test]
fn a_command_is_answered_202_with_its_event_once_it_is_kept() {
    let texts = golden();
    let mut test = serving(Does::Write, texts.clone());
    let answer = test.command(Some(ID), b"{}");
    let accepted = accepted(&answer);
    assert_eq!(accepted.command.0.to_string(), ID);
    assert_eq!(accepted.event, event_of(&texts[0]));
    assert_eq!(test.hubbed.texts(), vec![texts[0].clone()]);
    // The projections reflect the event before the answer: its cursor is theirs.
    let at: Position = accepted
        .cursor
        .as_str()
        .parse()
        .expect("the cursor of an event is its position");
    assert!(test.hubbed.hub.knows(&at));
    // The actor of the command is the actor of the credential, which no body names.
    assert!(matches!(
        lock(&test.actors).as_slice(),
        [Some(Actor::Person { .. })]
    ));
}

#[test]
fn the_same_command_twice_writes_once_and_is_answered_alike() {
    let texts = golden();
    let mut test = serving(Does::Write, texts.clone());
    let first = test.command(Some(ID), b"{}");
    let again = test.command(Some(ID), b"{}");
    assert_eq!(accepted(&first), accepted(&again));
    assert_eq!(test.ran(), 1);
    assert_eq!(test.hubbed.texts(), vec![texts[0].clone()]);
}

/// Two commands of one id in flight on the keeper at once are judged in the order in which they
/// were handed: the job of the second finds the first in the ledger, and writes nothing.
#[test]
fn the_same_command_twice_in_flight_writes_once() {
    let texts = golden();
    let mut test = serving(Does::Write, texts.clone());
    let running = test
        .hubbed
        .hub
        .hand_over(|store| InMemory::start(store, QUEUE_OF_JOBS))
        .expect("the keeper starts");
    let host = format!("127.0.0.1:{}", crate::daemon::hub::testing::PORT);
    let token = test.hubbed.token.clone();
    let headers = [
        ("Host", host.as_str()),
        ("Authorization", token.as_str()),
        ("Hive-Command", ID),
    ];
    let request = Request {
        method: "GET",
        path: ROUTE,
        query: "",
        headers: &headers,
        body: b"{}",
    };
    let waits = [
        test.hubbed.hub.serve(&request),
        test.hubbed.hub.serve(&request),
    ];
    let answers: Vec<Answer> = waits
        .into_iter()
        .map(|served| match served {
            Served::Waits(waiting) => test.hubbed.hub.answer_kept(waiting.kept_now()),
            other => panic!("a command waits for its job: {other:?}"),
        })
        .collect();
    assert_eq!(accepted(&answers[0]), accepted(&answers[1]));
    assert_eq!(test.ran(), 1);
    drop(test.hubbed.hub);
    let store = running.stop().expect("the keeper stops");
    assert_eq!(
        hive_store::contract::Reader::counts(&store.reader())
            .expect("the store counts")
            .held,
        1
    );
}

/// A job whose write is not kept leaves no answer under its id, whether its group did not commit or
/// its answer was dropped: the same command sent again runs its job again, and the log holds what
/// one run of it wrote.
#[test]
fn a_command_whose_write_is_not_kept_runs_again_under_its_id() {
    for (cut, how) in [(NOT_COMMITTED, "not committed"), (DROPPED, "dropped")] {
        let texts = golden();
        let mut test = serving(Does::Write, vec![texts[0].clone(), texts[0].clone()]);
        let keeper_cut = Arc::new(AtomicU8::new(cut));
        test.hubbed
            .hub
            .hand_over(move |store| {
                let keeper = Cutting {
                    store: Arc::new(Mutex::new(store)),
                    cut: keeper_cut,
                };
                Ok((keeper, ()))
            })
            .expect("the keeper of the test takes the store");
        let first = test.command(Some(ID), b"{}");
        assert_ne!(
            first.status, 202,
            "{how}: a command whose write is not kept is not accepted"
        );
        assert!(test.hubbed.texts().is_empty(), "{how}: nothing is kept");
        let again = accepted(&test.command(Some(ID), b"{}"));
        assert_eq!(again.event, event_of(&texts[0]), "{how}");
        assert_eq!(test.ran(), 2, "{how}: the job runs again under its id");
        assert_eq!(test.hubbed.texts(), vec![texts[0].clone()], "{how}");
    }
}

#[test]
fn the_id_again_with_another_body_is_the_conflict_of_its_route() {
    let texts = golden();
    let mut test = serving(Does::Write, texts.clone());
    accepted(&test.command(Some(ID), b"{}"));
    let other = test.command(Some(ID), br#"{"other":1}"#);
    assert_eq!(
        (other.status, other.body.as_slice()),
        (409, b"409".as_slice())
    );
    assert_eq!(test.ran(), 1);
    assert_eq!(test.hubbed.texts().len(), 1);
}

#[test]
fn a_refused_command_writes_nothing_and_its_id_is_answered_alike() {
    let mut test = serving(Does::Refuse, golden());
    for _ in 0..2 {
        let refused = test.command(Some(ID), b"{}");
        assert_eq!(
            (refused.status, refused.body.as_slice()),
            (422, b"422".as_slice())
        );
    }
    assert_eq!(test.ran(), 1);
    assert!(test.hubbed.texts().is_empty());
}

#[test]
fn a_command_without_its_id_runs_nothing() {
    let mut test = serving(Does::Write, golden());
    for id in [None, Some("1b4e28ba-2fa1-41d2-883f-0016d3cca427"), Some("")] {
        let answer = test.command(id, b"{}");
        assert_eq!(answer.status, 400, "{id:?}");
        assert!(String::from_utf8_lossy(&answer.body).contains("bad_parameter"));
    }
    assert_eq!(test.ran(), 0);
}

#[test]
fn a_job_that_fails_keeps_no_answer_under_its_id() {
    let mut test = serving(Does::Fail, golden());
    for _ in 0..2 {
        assert_eq!(test.command(Some(ID), b"{}").status, 500);
    }
    assert_eq!(test.ran(), 2);
}

/// A read that keeps the length of each body, or `None` of one that the store does not give.
struct Lengths {
    wants: std::vec::IntoIter<BodyRef>,
    took: Vec<(BodyRef, Option<usize>)>,
}

impl Reading for Lengths {
    fn next(&mut self) -> Option<BodyRef> {
        self.wants.next()
    }

    fn took(&mut self, body: BodyRef, bytes: Option<Vec<u8>>) {
        self.took.push((body, bytes.map(|bytes| bytes.len())));
    }

    fn answer(self: Box<Self>) -> Answer {
        answer(200)
    }
}

/// A hook waits for one step of a read at the most, so a step takes few bodies, and fewer where they are
/// large.
#[test]
fn a_step_of_a_read_takes_a_few_bodies_and_the_steps_take_each_once() {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [0; RANDOM_BYTES])));
    let mut put = |text: String| {
        let passed = Passed::through(&Clean, text.into_bytes()).expect("it passes");
        store.put(passed).expect("the store keeps it")
    };
    let small = (0..40).map(|n| format!("The words {n}."));
    let mut wants: Vec<BodyRef> = small.map(&mut put).collect();
    wants.extend((0..3).map(|n| put(format!("{n}").repeat(100 * 1024))));
    let unknown = format!("sha256:{}", "ab".repeat(32));
    wants.push(BodyRef::try_from(unknown).expect("a reference"));
    let mut read = Lengths {
        wants: wants.clone().into_iter(),
        took: Vec::new(),
    };
    let mut steps = Vec::new();
    loop {
        let before = read.took.len();
        let more = step(&mut read, &store);
        steps.push(read.took.len() - before);
        if !more {
            break;
        }
    }
    assert_eq!(
        steps,
        [16, 16, 10, 2],
        "by their number, and by their bytes"
    );
    let (bodies, lengths): (Vec<_>, Vec<_>) = read.took.into_iter().unzip();
    assert_eq!(bodies, wants);
    assert_eq!(lengths[42..], [Some(100 * 1024), None]);
}

/// A route of the server stays the server's beside a `Serve` that names its resource but was not
/// handed it: the list of the findings answers, and the `Serve` runs nothing.
#[test]
fn a_route_of_the_server_stays_its_own_beside_a_serve_that_names_it() {
    let mut test = beside(Does::Write, golden());
    let answer = test.command(Some(ID), b"");
    assert_eq!(
        answer.status,
        200,
        "{}",
        String::from_utf8_lossy(&answer.body)
    );
    assert_eq!(test.ran(), 0);
}

/// The writer's own copy of a projection holds what the jobs before the job that reads it wrote.
#[test]
fn the_own_copy_of_a_projection_follows_the_writes_of_the_jobs_before() {
    let texts = golden();
    let mut test = serving(Does::Count, texts[2..].to_vec());
    test.hubbed
        .hub
        .grow(texts[..2].to_vec())
        .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
    accepted(&test.command(Some(ID), b"{}"));
    accepted(&test.command(Some("019af463-8f9b-7001-8203-04050607080a"), b"{}"));
    assert_eq!(*lock(&test.counts), [2, 3]);
}

#[test]
fn an_id_is_kept_for_24_hours_and_a_write_not_kept_is_forgotten() {
    let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let later =
        |millis: i64| Timestamp::from_unix_millis(at.unix_millis() + millis).expect("a time");
    let id = ID.parse().expect("an id");
    let decided = Decided::Refused(answer(422));
    let (a, b) = (Sent::of("/v1/x", b"a"), Sent::of("/v1/x", b"b"));
    let mut ledger = Ledger::default();
    assert_eq!(ledger.find(id, a, at), Found::New);
    let mut says = Members::new();
    says.insert("binds".to_owned(), serde_json::json!([]));
    ledger.keep(id, a, (decided.clone(), says.clone()), at);
    let day = 24 * 3_600_000;
    assert_eq!(
        ledger.find(id, a, later(day - 1)),
        Found::Again(decided.clone(), says.clone())
    );
    assert_eq!(ledger.find(id, b, later(day - 1)), Found::Conflict);
    assert_eq!(ledger.find(id, a, later(day)), Found::New);
    ledger.keep(id, a, (decided.clone(), says.clone()), later(day));
    // A write that was not kept forgets the id that it kept, and no later one.
    ledger.forget(id, at);
    assert_eq!(ledger.find(id, a, later(day)), Found::Again(decided, says));
    ledger.forget(id, later(day));
    assert_eq!(ledger.find(id, a, later(day)), Found::New);
}

#[test]
fn a_part_writes_through_the_hub_and_the_projections_follow() {
    let texts = golden();
    let hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let hub: Arc<Mutex<Hub<MemoryStore>>> = Arc::new(Mutex::new(hubbed.hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    let text = texts[0].clone();
    let wrote = Arc::new(Mutex::new(None));
    let at = Arc::clone(&wrote);
    writer
        .write(Box::new(move |writing| {
            *lock(&at) = Some(record(writing, text)?);
            Ok(())
        }))
        .unwrap_or_else(|not| panic!("the write is kept: {not}"));
    let Some(Decided::Recorded { at, .. }) = lock(&wrote).take() else {
        panic!("the job wrote its event");
    };
    assert!(lock(&hub).knows(&at));
    let failed = writer.write(Box::new(|_| Err(StoreError::new("the part fails"))));
    assert!(failed.is_err());
}

/// A part is given what its job decided, once that is kept and the projections reflect it. A job that fails
/// gives its error, one that refuses writes nothing, and none runs while steer is off.
#[test]
fn a_part_decides_through_the_hub_and_is_given_what_it_decided() {
    let texts = golden();
    let hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let hub: Arc<Mutex<Hub<MemoryStore>>> = Arc::new(Mutex::new(hubbed.hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    let off = writer.decide(Box::new(|_| panic!("steer is off")));
    assert!(matches!(off, Ok(Decided::Refused(answer)) if answer.status == 422));
    lock(&hub).steers();
    let text = texts[0].clone();
    let decided = writer.decide(Box::new(move |deciding| {
        // The writer's own copy of the inbox and the bodies are those of a command.
        deciding.inbox(&mut |_| ())?;
        let _ = deciding.blobs();
        record(deciding, text)
    }));
    let Ok(Decided::Recorded { event, at }) = decided else {
        panic!("the job is kept");
    };
    assert_eq!(event, event_of(&texts[0]));
    assert!(lock(&hub).knows(&at));
    let refused = writer.decide(Box::new(|_| Ok(Decided::Refused(answer(422)))));
    assert!(matches!(refused, Ok(Decided::Refused(answer)) if answer.status == 422));
    let failed = writer.decide(Box::new(|_| Err(StoreError::new("the part fails"))));
    assert!(matches!(failed, Err(NotWritten::Store(_))));
}

/// A part acts outside on the answer to its job, as it ends a session, so that answer comes once the job is synced.
#[test]
fn a_part_is_answered_once_its_job_is_synced() {
    let text = golden()[0].clone();
    let mut hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let mut noted = None;
    let running = hubbed.hub.hand_over(|store| {
        let (keeper, running) = Holding::start(store)?;
        noted = Some(keeper.clone());
        Ok((keeper, running))
    });
    let running = running.expect("the writer starts");
    let keeper = noted.expect("the hub has the keeper");
    let hub: Arc<Mutex<Hub<MemoryStore>>> = Arc::new(Mutex::new(hubbed.hub));
    lock(&hub).steers();
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    let handed = keeper.asked().len();
    let decided = writer.decide(Box::new(move |deciding| record(deciding, text)));
    assert!(matches!(decided, Ok(Decided::Recorded { .. })));
    assert_eq!(keeper.asked().get(handed), Some(&Durability::Synced));
    running.stop().expect("the keeper ends");
}

/// A part sees what the API shows, once the hub reflects what the part wrote. The hub may have handed its store over,
/// as that of a daemon has: then a call has to wait for its turn at the projections, which the debug build asserts.
#[test]
fn a_part_sees_what_the_daemon_shows() {
    for is_handed_over in [false, true] {
        sees_what_the_daemon_shows(is_handed_over);
    }
}

fn sees_what_the_daemon_shows(is_handed_over: bool) {
    let texts = golden();
    let mut hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let running = is_handed_over.then(|| {
        let running = (hubbed.hub).hand_over(|store| InMemory::start(store, QUEUE_OF_JOBS));
        running.expect("the writer starts")
    });
    let hub: Arc<Mutex<Hub<MemoryStore>>> = Arc::new(Mutex::new(hubbed.hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    let runs = || {
        let mut runs = Vec::new();
        writer.shows(&mut |views, facts, inbox| {
            let (page, _) = views
                .runs(&Keep::default(), None, 10)
                .expect("the views read");
            // What no view says is of the same moment.
            assert_eq!(facts.tree.runs().len(), page.len());
            assert!(inbox.entries().is_empty());
            runs.push(page.len());
        });
        runs
    };
    assert_eq!(runs(), [0]);
    let starts = |text: &&String| text.contains("\"kind\":\"run.started\"");
    let text = texts.iter().find(starts).expect("a run starts").clone();
    let kept = writer.write(Box::new(move |writing| record(writing, text).map(|_| ())));
    assert!(kept.is_ok());
    assert_eq!(runs(), [1], "a part sees another state than the API");
    if let Some(running) = running {
        running.stop().expect("the keeper ends");
    }
}

/// What answers the commands of the sessions also answers for a resource that it names and that the server does
/// not serve, while steer is on, and the installation names it then.
#[test]
fn the_part_of_the_sessions_answers_for_a_resource_of_its_own_while_it_stands() {
    struct Rotates;
    impl Serve for Rotates {
        fn resources(&self) -> &'static [Resource] {
            &[Resource::Rotations]
        }

        fn stands(&self, steer: bool) -> bool {
            steer
        }

        fn answer(&self, _: Asking<'_>, _: &Serving<'_>) -> Reply {
            Reply::Whole(answer(200))
        }
    }
    let mut hubbed = hub_with(7, |parts, _| Hub::new(parts));
    hubbed.hub.steered_by(Box::new(Rotates));
    let token = hubbed.token.clone();
    for is_on in [false, true] {
        if is_on {
            hubbed.hub.steers();
        }
        let path = format!(
            "/v1/rotations/{}",
            AgentId::new(Timestamp::MIN, [4; RANDOM_BYTES])
        );
        let read = hubbed.ask("GET", &path, &token, &[], b"");
        assert_eq!(read.status, if is_on { 200 } else { 501 }, "steer: {is_on}");
        let installation = hubbed.ask("GET", "/v1/installation", &token, &[], b"");
        let said = String::from_utf8_lossy(&installation.body).contains("\"rotations\"");
        assert_eq!(said, is_on, "steer: {is_on}");
    }
}

/// The folder that a line of the stream reports is asked of the file system as that of a hook is: as it
/// is, and once while it stays the same.
#[test]
fn the_folder_of_a_line_is_asked_for_as_that_of_a_hook() {
    const SESSION: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";
    for (system, cwd, other) in [
        (System::Windows, r"\\cedar\work\shop", r"\\oak\work\shop"),
        (
            System::Windows,
            r"C:\work\shop",
            r"C:\work\shop\.claude\worktrees\a",
        ),
        (System::Linux, "/work/shop", "/net/cedar/shop"),
    ] {
        let places = Arc::new(Noted::new(system, &[]));
        let given = Arc::clone(&places);
        let hubbed = hub_with(7, move |parts, _| {
            let mut hub = Hub::new(parts);
            hub.resolve_on(given as _);
            hub
        });
        let writer = Through(Arc::new(Mutex::new(hubbed.hub)));
        let declaration = hive_claude::adapter::declaration();
        let id = ExternalId::from_reported(SESSION).expect("an id");
        let mut asked = Vec::new();
        for folder in [cwd, cwd, other, other] {
            let line = serde_json::json!({
                "type": "system", "subtype": "init", "session_id": SESSION,
                "cwd": folder, "model": "a-model",
            })
            .to_string();
            let mut observed = None;
            writer.observing(&mut |cx| {
                let input = Input::new(&Source::LaunchStream, line.as_bytes());
                observed = Some(hive_claude::launch::stream::observe(
                    &declaration,
                    input,
                    &id,
                    cx,
                ));
            });
            let before = places.asked().len();
            writer
                .take(
                    &declaration.harness,
                    observed.expect("the line is observed"),
                    None,
                )
                .unwrap_or_else(|not| panic!("the line is taken: {not}"));
            asked.push(places.asked()[before..].to_vec());
        }
        assert_eq!(asked[0], [cwd], "the start asks for the folder as it is");
        assert!(asked[1].is_empty(), "the same folder is asked for again");
        assert!(asked[3].is_empty(), "the other folder is asked for again");
    }
}

/// A hub whose door holds the setting steer as `on`.
fn steering(on: bool) -> Hubbed {
    hub_with(7, move |mut parts, _| {
        parts.door.steer = on;
        Hub::new(parts)
    })
}

/// The commands of a session go to what the part that holds the sessions gave the hub, while the
/// setting steer is on, and to nothing while it is off. The other routes of the sessions stay the
/// server's, and a message, which needs the setting too, is no command of a session.
#[test]
fn the_commands_of_a_session_go_to_the_part_that_holds_them_while_steer_is_on() {
    let given = |hubbed: &mut Hubbed, texts: Vec<String>| {
        let ran: Arc<AtomicUsize> = Arc::default();
        hubbed.hub.steered_by(Box::new(Commands {
            does: Does::Write,
            texts: Arc::new(Mutex::new(texts)),
            ran: Arc::clone(&ran),
            actors: Arc::default(),
            counts: Arc::default(),
            own: Arc::default(),
        }));
        ran
    };
    let ask = |hubbed: &mut Hubbed, method: &str, path: &str| {
        let token = hubbed.token.clone();
        let more = [("Hive-Command", ID), ("Content-Type", "application/json")];
        hubbed.ask(method, path, &token, &more, b"{}")
    };
    let texts = golden();
    let session = "/v1/sessions/019af463-8f9b-7001-8203-04050607080a";
    let mut on = steering(true);
    let list = ask(&mut on, "GET", "/v1/sessions");
    for path in [
        "/v1/sessions".to_owned(),
        format!("{session}/prompt"),
        format!("{session}/interrupt"),
        format!("{session}/stop"),
    ] {
        let mut on = steering(true);
        let ran = given(&mut on, vec![texts[0].clone()]);
        assert_eq!(
            accepted(&ask(&mut on, "POST", &path)).event,
            event_of(&texts[0])
        );
        assert_eq!(ran.load(Ordering::SeqCst), 1, "{path} reached another");
        let mut off = steering(false);
        let ran = given(&mut off, vec![texts[0].clone()]);
        assert_eq!(
            ask(&mut off, "POST", &path).status,
            422,
            "{path} while steer is off"
        );
        assert_eq!(
            ran.load(Ordering::SeqCst),
            0,
            "{path} ran while steer is off"
        );
    }
    let ran = given(&mut on, Vec::new());
    assert_eq!(ask(&mut on, "GET", "/v1/sessions").status, list.status);
    assert_eq!(
        ran.load(Ordering::SeqCst),
        0,
        "a read of the sessions reached the commands"
    );
    let message = ask(&mut on, "POST", "/v1/messages");
    assert_eq!(message.status, 501, "a message has no part yet");
    assert_eq!(
        ran.load(Ordering::SeqCst),
        0,
        "a message reached the commands of a session"
    );
}

/// The texts of the log of a hub, which holds fewer than the bound of one read.
fn texts_in(hub: &Mutex<Hub<MemoryStore>>) -> Vec<String> {
    let reader = lock(hub).reader_apart();
    let page = reader
        .read(&Scope::All, None, NonZeroUsize::MIN.saturating_add(4095))
        .expect("the store reads");
    page.entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Event(stored) => Some(stored.text.get().to_owned()),
            Entry::Left { .. } => None,
        })
        .collect()
}

/// What a control of a part observed of a line is in the log once the call returned, and the next
/// line is observed over it. The same line taken again, as after a start of the daemon that reads
/// the stream from its first byte, writes nothing more.
#[test]
fn what_a_control_observed_is_kept_and_seen_by_the_next_line_once_it_is_taken() {
    let hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let hub: Arc<Mutex<Hub<MemoryStore>>> = Arc::new(Mutex::new(hubbed.hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    let adapter = hive_claude::adapter::ClaudeCode::observing();
    let line = br#"{"hook_event_name":"SessionStart","session_id":"5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36","cwd":"/work/shop","source":"startup","model":"a-model"}"#;
    // The line's session is the one that its events name. A line whose events the log holds gives
    // none, so the second look is told the session of the first.
    let observe = |of: Option<SessionId>| {
        let mut given = None;
        writer.observing(&mut |cx| {
            let observed = adapter
                .observe(Input::new(&Source::Hook, line), cx)
                .expect("the line is observed");
            let session = of.or_else(|| observed.events.iter().find_map(|event| event.session));
            let started = session.map(|session| cx.known.started(session));
            given = Some((observed, started));
        });
        given.expect("the daemon gives the context of an observation")
    };
    let (first, started) = observe(None);
    assert!(!first.events.is_empty(), "the line gives no event");
    assert_eq!(started, Some(false));
    let harness = &adapter.declaration().harness;
    writer
        .take(harness, first.clone(), None)
        .unwrap_or_else(|not| panic!("the line is kept: {not}"));
    let kept = texts_in(&hub);
    assert!(
        first
            .events
            .iter()
            .all(|event| kept.iter().any(|text| event_of(text) == event.id)),
        "the call returned before the store held the events of the line"
    );
    let session = first.events.iter().find_map(|event| event.session);
    let (_, started) = observe(session);
    assert_eq!(started, Some(true), "the next line is not observed over it");
    writer
        .take(harness, first, None)
        .unwrap_or_else(|not| panic!("the line is taken again: {not}"));
    assert_eq!(texts_in(&hub), kept, "a line was kept twice");
}

/// A line that a part hands, whose job is done while something else has the projections, waits for them with
/// the hub free, so that the hooks and the other calls go on. An observation of a part has them here, for as
/// long as the test likes.
#[test]
fn a_line_of_a_part_that_waits_for_the_projections_leaves_the_hub_free() {
    let mut hubbed = hub_with(7, |parts, _| Hub::new(parts));
    let _ = (hubbed.hub)
        .hand_over(crate::daemon::keep::testing::Holding::start)
        .expect("the keeper starts");
    let hub: Arc<Mutex<Hub<MemoryStore>>> = Arc::new(Mutex::new(hubbed.hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    let adapter = hive_claude::adapter::ClaudeCode::observing();
    let line = br#"{"hook_event_name":"SessionStart","session_id":"5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36","cwd":"/work/shop","source":"startup","model":"a-model"}"#;
    let mut given = None;
    writer.observing(&mut |cx| {
        given = Some(adapter.observe(Input::new(&Source::Hook, line), cx));
    });
    let observed = given
        .expect("the daemon gives the context of an observation")
        .expect("the line is observed");
    let (release, released) = std::sync::mpsc::channel::<()>();
    let (held, holds) = std::sync::mpsc::channel::<()>();
    let observes = {
        let writer = Arc::clone(&writer);
        std::thread::spawn(move || {
            writer.observing(&mut |_| {
                let _ = held.send(());
                let _ = released.recv();
            });
        })
    };
    (holds.recv_timeout(WAIT)).expect("the observation has the projections");
    let (done, taken) = std::sync::mpsc::channel();
    let takes = {
        let harness = adapter.declaration().harness.clone();
        std::thread::spawn(move || {
            let took = writer.take(&harness, observed, None);
            let _ = done.send(took.map_err(|not| not.to_string()));
        })
    };
    // The hub is asked on, also after the store holds the line, when the call wants the projections.
    let (asked, free) = std::sync::mpsc::channel::<()>();
    let asks = {
        let hub = Arc::clone(&hub);
        std::thread::spawn(move || {
            let (_open, pause) = std::sync::mpsc::channel::<()>();
            let mut after = 0;
            while after < 20 {
                after += usize::from(!texts_in(&hub).is_empty());
                let _ = pause.recv_timeout(std::time::Duration::from_millis(5));
            }
            let _ = asked.send(());
        })
    };
    let was_free = free.recv_timeout(WAIT);
    let early = taken.try_recv();
    let _ = release.send(());
    let took = taken.recv_timeout(WAIT);
    for thread in [observes, takes, asks] {
        thread.join().expect("a thread of the test ends");
    }
    assert_eq!(
        was_free,
        Ok(()),
        "the call held the hub while it waited for the projections: look at take in crates/hive/src/daemon/served.rs"
    );
    assert!(
        early.is_err(),
        "the call returned before the projections took the line: {early:?}"
    );
    assert_eq!(took, Ok(Ok(())));
}

/// The ledger keeps of a command the SHA-256 of its path, a line feed and its body, and no byte
/// of the body: a use of a secret, whose body holds the token of a grant, is told from the same
/// use with another token, and from the same body at another path, by that digest alone.
#[test]
fn the_ledger_keeps_the_digest_of_what_a_command_sent_and_no_body() {
    let path = "/v1/secrets/s-one/use";
    let body = br#"{"grant":"a-token-of-the-test"}"#;
    let sent = Sent::of(path, body);
    let whole: [u8; 32] = Sha256::digest([path.as_bytes(), b"\n", body].concat()).into();
    assert_eq!(
        sent,
        Sent(whole),
        "the digest of the path, a line feed and the body"
    );
    assert_eq!(
        sent,
        Sent::of(path, body),
        "the same command, the same digest"
    );
    assert_ne!(
        sent,
        Sent::of(path, br#"{"grant":"a-token-of-the-tesu"}"#),
        "another token, another digest"
    );
    assert_ne!(
        sent,
        Sent::of("/v1/secrets/s-two/use", body),
        "another path, another digest"
    );
    assert_eq!(
        std::mem::size_of::<Sent>(),
        32,
        "what the ledger keeps of a command is its digest alone"
    );
}

/// How long a test of the pace waits, a bound of a timer that a test that passes never reaches.
const WAIT: std::time::Duration = std::time::Duration::from_secs(30);

/// A stop that begins after a part that gives way asked whether the daemon stops, and before it
/// waits, as one that begins between the two looks of [`Flight::give_way`], ends the wait: the
/// stop wakes the watch, the part finds the stop at its next look, and it gives way no more while
/// a job of the hub is still in flight. The stop of the test begins inside the first look at it,
/// which still answers that the daemon does not stop, so it stands in for a stop that begins just
/// after that look; a part that marked the watch as read after that look would miss the wake and
/// wait for the job or its bound.
#[test]
fn a_stop_that_begins_between_the_looks_of_a_part_that_gives_way_ends_its_wait() {
    let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let clock = SimulatedClock::new(at);
    let flight = Arc::new(Flight::default());
    // A job of the hub that the writer holds through the stop.
    let aloft = flight.flying(at);
    let (looks, stopped) = (AtomicUsize::new(0), AtomicBool::new(false));
    let stops = || {
        if looks.fetch_add(1, Ordering::SeqCst) == 0 {
            stopped.store(true, Ordering::SeqCst);
            flight.wake();
            return false;
        }
        stopped.load(Ordering::SeqCst)
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    runtime.block_on(async {
        let mut most = Deadline::after(WAIT);
        flight.give_way(&clock, &mut most, &stops).await;
    });
    assert_eq!(
        looks.load(Ordering::SeqCst),
        2,
        "the part looked at the stop again once the stop woke it, and found it before its bound"
    );
    drop(aloft);
}

/// Whoever waits for what is under way waits for every command of it, whichever of them ends first.
#[test]
fn the_wait_for_what_is_under_way_ends_with_the_last_of_it() {
    let under_way = Underway::default();
    let ids = [ID, "019af463-8f9b-7002-8203-040506070809"];
    let ids = ids.map(|id| id.parse::<AnyUuid>().expect("an id"));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime of the test");
    runtime.block_on(async {
        for last in [0, 1] {
            let begun = |id| under_way.begin(id, Sent::of(ROUTE, b"")).ok().expect("new");
            let mut both = ids.map(|id| Some(begun(id)));
            let mut grace = Deadline::after(WAIT);
            let mut waits = std::pin::pin!(under_way.empty(&mut grace));
            let mut is_over = async || {
                std::future::poll_fn(|with| Poll::Ready(waits.as_mut().poll(with).is_ready())).await
            };
            assert!(!is_over().await, "both are under way");
            both[1 - last] = None;
            assert!(!is_over().await, "one of them still is");
            both[last] = None;
            assert!(is_over().await);
        }
    });
}

/// What a job writes over the store of a test stands there, and the job sees it.
#[test]
fn a_job_over_the_store_of_a_test_writes_there_and_sees_what_it_wrote() {
    let clock = SimulatedClock::new(Timestamp::from_unix_millis(0).expect("a time"));
    let id = draw(&clock, &SeededEntropy::new(1)).expect("seeded entropy draws");
    let mut store = MemoryStore::new(StoreId::new(id));
    let event = examples().into_iter().next().expect("an example");
    let text = serde_json::to_string(&event).expect("an event is JSON");
    let reader = store.reader();
    let mut writing = OverStore::new(&mut store, reader);
    let seen = |writing: &dyn Writing| {
        let mut entries = None;
        writing.view(&mut |reader| {
            let page = reader.read(&Scope::All, None, std::num::NonZeroUsize::MAX);
            entries = Some(page.expect("the store reads").entries.len());
        });
        entries
    };
    assert_eq!(seen(&writing), Some(0));
    writing
        .writer()
        .append(vec![text])
        .expect("the store takes the event");
    assert_eq!(seen(&writing), Some(1));
}

/// The job of a part over the store of a test puts a body and reads it, and over a writer alone it has
/// none.
#[test]
fn a_job_over_the_store_of_a_test_reaches_bodies_where_it_was_given_them() {
    let clock = SimulatedClock::new(Timestamp::from_unix_millis(0).expect("a time"));
    let id = draw(&clock, &SeededEntropy::new(1)).expect("seeded entropy draws");
    let mut store = MemoryStore::new(StoreId::new(id));
    let reader = store.reader();
    let mut writing = OverStore::with_bodies(&mut store, reader);
    let bodies = writing.bodies().expect("the job was given them");
    let put = bodies.put(hive_store::blobs::clean::passed(b"a body"));
    let put = put.expect("the store takes the body");
    assert_eq!(bodies.get(&put).expect("it is there"), b"a body");
    let reader = store.reader();
    let mut writing = OverStore::new(&mut store, reader);
    assert!(writing.bodies().is_none());
}

/// Work that acts is refused until the door has left its judgement, so that none acts where a caller forgot that.
#[test]
fn work_that_acts_is_refused_where_nobody_judges_it() {
    let acts = Arc::new(AtomicBool::new(false));
    let acted = Arc::clone(&acts);
    let work = move |judges: Judges<'_>| {
        judges()?;
        acted.store(true, Ordering::SeqCst);
        Ok(
            Box::new(|_: &mut dyn Deciding| Ok(Decided::Refused(refuse(ErrorCode::Internal))))
                as Job,
        )
    };
    let working = Working::acting(work, refuse(ErrorCode::CommandConflict));
    let gave = (working.work)();
    assert_eq!(gave.err().map(|refused| refused.status), Some(500));
    assert!(!acts.load(Ordering::SeqCst));
}
