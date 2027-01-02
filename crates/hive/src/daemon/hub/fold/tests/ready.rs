//! The rows of the folded groups that are read before a call takes the hub, and what may come
//! between that read and the call (`fold/ready.rs`).

use core::num::NonZeroUsize;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hive_api::contract::door::Token;
use hive_api::contract::error::Problem;
use hive_api::server::read::{Projected, Rows};
use hive_api::server::rows::{COSTS, SESSIONS, cost_lines_of_session, sessions_of_cost_in};
use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::id::{RANDOM_BYTES, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::position::{Position, StoreId};
use hive_store::contract::{Store as _, StoreError};
use hive_store::log::fold::{
    Folded, FoldedAt, FoldedRead, FoldedWrite as _, Group, Key, Mark, MemoryFolds, Narrow, Order,
    Place, Row,
};
use hive_store::log::writer::Log;
use hive_store::sqlite::SqliteStore;
use hive_testkit::mock_api::golden::GoldenLog;
use serde_json::Value;
use uuid::Uuid;

use crate::daemon::inbox::sender::UNASKED;
use crate::daemon::keep::QUEUE_OF_JOBS;
use crate::daemon::listen::listed_now;
use crate::daemon::live::{Feed as _, Feeding};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Reply, Serving, Through, Write as _};
use hive_api::contract::live::Frame;
use hive_api::contract::resource::Resource;
use hive_api::server::Asking;
use hive_api::server::stream::Next;

use super::super::super::{
    Beside, Hub, Request, Served, Writes, lock, projected, step_apart, with_the_turn,
};
use super::super::ready::{Call, MOST_OF_ALL, ROUNDS, Ready, RowsOfCall};
use super::super::{Handed, Hashes, Keys, Wanted, rows_of};
use super::before::{of_the_step, post_beside};
use super::{
    Bench, DAY_MS, PORT, Stamp, after, answered, ends_of, folded, latest, logs, post, same,
    targets, texts, tick,
};

/// The rows of a store, which counts what is read of them.
struct Disk {
    rows: Box<dyn FoldedRead + Send + Sync>,
    noted: Arc<Noted>,
}

/// What a [`Disk`] noted.
#[derive(Default)]
struct Noted {
    /// How often it was read.
    reads: AtomicUsize,
    /// Whether every read of it fails.
    fails: AtomicBool,
    /// What comes once while a page is read or a key is looked for, after the store gave its rows.
    during: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl Noted {
    /// How often the rows were read since the last call.
    fn reads(&self) -> usize {
        self.reads.swap(0, Ordering::SeqCst)
    }

    /// Runs what comes once while the store is read.
    fn meanwhile(&self) {
        let during = lock(&self.during).take();
        if let Some(during) = during {
            during();
        }
    }
}

impl Disk {
    /// The rows `rows`, and what is noted of them.
    fn of(rows: Box<dyn FoldedRead + Send + Sync>) -> (Self, Arc<Noted>) {
        let noted = Arc::<Noted>::default();
        let disk = Self {
            rows,
            noted: Arc::clone(&noted),
        };
        (disk, noted)
    }

    fn read(&self) -> Result<&dyn FoldedRead, StoreError> {
        self.noted.reads.fetch_add(1, Ordering::SeqCst);
        if self.noted.fails.load(Ordering::SeqCst) {
            return Err(StoreError::new("the disk failed"));
        }
        Ok(self.rows.as_ref())
    }
}

impl FoldedRead for Disk {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let page = (self.read()?).page(mark, family, order, after, narrow, limit);
        self.noted.meanwhile();
        page
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.read()?.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        let found = self.read()?.found(key);
        self.noted.meanwhile();
        found
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.read()?.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.read()?.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.read()?.folded()
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        self.read()?.keys(each)
    }
}

/// A hub of `bench` that folds, with what is noted of the rows that its calls read themselves and
/// of those that are read before them.
fn watched(bench: &mut Bench) -> (Hub<SqliteStore>, Arc<Noted>, Arc<Noted>) {
    let (itself, by_calls) = Disk::of(bench.store_reader());
    let (before, by_none) = Disk::of(bench.store_reader());
    let mut hub = bench.hub_by(rows_of::<SqliteStore>, Box::new(itself));
    hub.read_rows_before_on(Arc::new(before));
    (hub, by_calls, by_none)
}

/// The answers of `hub` to `targets` where each call reads the rows itself.
fn answered_itself(hub: &mut Hub<SqliteStore>, targets: &[String]) -> Vec<(String, u16, Value)> {
    let before = hub.fold.as_mut().expect("the hub folds").before.take();
    let gave = answered(hub, targets);
    hub.fold.as_mut().expect("the hub folds").before = before;
    gave
}

/// Every answer that reads, on every golden log but the two largest, and on the seed, each with
/// every session and run ended and folded, is the same with its rows read before its call as with
/// the call reading them itself, and no call reads a row of the store. Every list, every view and
/// the costs read rows.
#[test]
fn no_call_that_answers_reads_a_row_of_the_store() {
    let mut read = BTreeSet::new();
    let small =
        |(name, _): &(String, GoldenLog)| !name.ends_with("ep-7") && !name.ends_with("export-214");
    for (name, mut log) in logs().into_iter().filter(small) {
        let ends = ends_of(&log.texts, 0).1;
        log.texts.extend(ends);
        let at = after(latest(&log.texts), 2 * DAY_MS + 3_600_000);
        let mut bench = Bench::new("fold-ready", at);
        bench.append(&log.texts);
        let mut whole = bench.hub(false);
        let mut targets = targets(&mut whole);
        targets.retain(|target| target.starts_with("GET "));
        bench.back(whole);
        let (mut hub, by_calls, before) = watched(&mut bench);
        tick(&mut hub);
        assert!(folded(&hub) > 0, "{name}: groups folded");
        for target in targets {
            let _ = by_calls.reads();
            let asked = [target.clone()];
            let want = answered_itself(&mut hub, &asked);
            let itself = by_calls.reads();
            let _ = before.reads();
            let got = answered(&mut hub, &asked);
            assert_eq!(
                by_calls.reads(),
                0,
                "{name}: {target}: a call reads the store under the lock of the hub (RowsOfCall in crates/hive/src/daemon/hub/fold/ready.rs)"
            );
            assert_eq!(
                before.reads() > 0,
                itself > 0,
                "{name}: {target}: what the call would read is read before it"
            );
            same(&got, &want, &name);
            if itself > 0 {
                let path = target.split(['?', ' ']).nth(1).unwrap_or_default();
                read.insert(path.split('/').nth(2).unwrap_or_default().to_owned());
            }
        }
    }
    for resource in [
        "runs",
        "agents",
        "sessions",
        "placements",
        "accounts",
        "cost",
    ] {
        assert!(
            read.contains(resource),
            "{resource} reads rows of the folded groups: {read:?}"
        );
    }
}

/// A resource whose every route reads a session, and which counts how often it is asked.
struct OfASession(SessionId, Arc<AtomicUsize>);

impl Serve for OfASession {
    fn resources(&self) -> &'static [Resource] {
        &[Resource::Inbox]
    }

    fn answer(&self, _: Asking<'_>, serving: &Serving<'_>) -> Reply {
        self.1.fetch_add(1, Ordering::SeqCst);
        let session = serving.state.views.session(self.0);
        let found = session.is_ok_and(|session| session.is_some());
        Reply::Whole(hive_api::server::json(
            if found { 200 } else { 404 },
            &serde_json::json!({}),
        ))
    }
}

/// A command is answered by its first call, whatever rows it reads, so that nothing that it does is
/// done twice. A read is asked once more, once its rows are read.
#[test]
fn a_command_is_called_once() {
    let mut bench = Bench::new("fold-ready-command", first_of_the_week());
    let (mut hub, by_calls, _) = watched(&mut bench);
    let sessions = posted(&bench, &mut hub, &[of_the_step(0)]);
    folds(&bench, &mut hub);
    assert_eq!(folded(&hub), 1, "the session folded");
    let asked = Arc::new(AtomicUsize::new(0));
    hub.serving_resource(Box::new(OfASession(sessions[0], Arc::clone(&asked))));
    let _ = by_calls.reads();
    let command = (
        "POST",
        "/v1/inbox/01900000-0000-7000-8000-000000000001/defer",
    );
    assert!(
        called(&mut hub, command, Ready::default()).is_ok(),
        "a command is answered by its first call"
    );
    let times = asked.swap(0, Ordering::SeqCst);
    assert_eq!((times, by_calls.reads() > 0), (1, true), "it reads itself");
    let (_, rounds) = asked_with(&mut hub, "/v1/inbox", |_| {});
    let times = asked.swap(0, Ordering::SeqCst);
    assert_eq!((times, rounds, by_calls.reads()), (2, 1, 0), "a read");
}

/// What a part is shown of a session that folded is read with the hub free as well: its look runs once more then, and
/// what the last run found stands.
#[test]
fn a_part_is_shown_a_folded_session_with_no_read_under_the_hub() {
    let mut bench = Bench::new("fold-ready-part", first_of_the_week());
    let (mut hub, by_calls, before) = watched(&mut bench);
    let sessions = posted(&bench, &mut hub, &[of_the_step(0)]);
    folds(&bench, &mut hub);
    assert_eq!(folded(&hub), 1, "the session folded");
    let hub = Arc::new(Mutex::new(hub));
    let (_, _) = (by_calls.reads(), before.reads());
    let (mut looks, mut found) = (0, false);
    Through(Arc::clone(&hub)).shows(&mut |views, _, _| {
        looks += 1;
        let session = views.session(sessions[0]);
        found = session.is_ok_and(|session| session.is_some());
    });
    assert!(found, "the part is shown the session");
    assert_eq!(by_calls.reads(), 0, "the look reads no store under the hub");
    assert!(before.reads() > 0 && looks > 1, "{looks} looks");
}

/// A list and a stream of the events that a project narrows judge each event by the row of its run
/// once the run folded, and no judgement reads the store with the hub held: the rows of the runs of
/// a page are read between two looks.
#[test]
fn the_events_of_folded_runs_are_judged_with_no_read_under_the_hub() {
    let mut bench = Bench::new("fold-ready-events", first_of_the_week());
    let (mut hub, by_calls, before) = watched(&mut bench);
    posted(&bench, &mut hub, &[of_the_step(0), of_the_step(1)]);
    folds(&bench, &mut hub);
    assert_eq!(folded(&hub), 2, "both sessions folded");
    let events = texts(&hub);
    let start: Value = (events.iter())
        .map(|text| serde_json::from_str(text).expect("an event"))
        .find(|event: &Value| event["kind"] == "run.started")
        .expect("a run started");
    let project = start["data"]["project"]
        .as_str()
        .expect("its project")
        .to_owned();
    let newest = hub.projections().at().copied().expect("the log");
    let Writes::Own(store) = &hub.writes else {
        panic!("the hub writes its store");
    };
    let reader = store.reader();
    let target = format!("/v1/events?limit=1000&project={project}");
    let want = answered_itself(&mut hub, &[format!("GET {target}")])
        .remove(0)
        .2;
    let want = want["items"].as_array().expect("its items").len();
    assert!(
        want > 0 && by_calls.reads() > 0,
        "{want} events, by their rows"
    );
    let hub = Arc::new(Mutex::new(hub));
    let _ = before.reads();
    let Ok(Served::List(listing)) = served(&mut lock(&hub), ("GET", &target), Ready::default())
    else {
        panic!("a list of the events");
    };
    let answer = listed_now(&hub, &listing);
    let listed: Value = serde_json::from_slice(&answer.body).expect("an answer in JSON");
    let listed = listed["items"].as_array().expect("its items").len();
    assert_eq!(listed, want, "every event of the project");
    assert_eq!(by_calls.reads(), 0, "the list reads no store under the hub");
    let read = before.reads();
    assert!((1..=8).contains(&read), "each row once: {read}");

    // The cursor of the beginning of the log.
    let start = format!("{}.0", newest.store());
    let target = format!("/v1/events/live?project={project}&after={start}");
    let Ok(Served::Stream(mut stream)) =
        served(&mut lock(&hub), ("GET", &target), Ready::default())
    else {
        panic!("a stream of the events");
    };
    let feed = Feeding::new(Arc::clone(&hub), reader);
    let mut streamed = 0;
    while let Next::Frame(frame) = feed
        .next(&mut stream, Some(&newest))
        .expect("the log reads")
    {
        streamed += usize::from(matches!(frame, Frame::Event(_)));
    }
    assert_eq!(streamed, want, "every event of the project");
    assert_eq!(
        by_calls.reads(),
        0,
        "the stream reads no store under the hub"
    );
    assert!(before.reads() > 0, "the rows are read before each look");
}

/// The targets that the tests of what comes between ask.
const TARGETS: [&str; 5] = [
    "/v1/cost?by=session",
    "/v1/sessions",
    "/v1/runs",
    "/v1/agents",
    "/v1/accounts",
];

/// The time of the first hook of the week.
fn first_of_the_week() -> Timestamp {
    of_the_step(0)[0].0.at
}

/// Posts the hooks of the sessions `steps`, and gives each of them a request with its tokens, which
/// the costs count: the sessions, in their order.
fn posted(
    bench: &Bench,
    hub: &mut Hub<SqliteStore>,
    steps: &[Vec<(Stamp, String)>],
) -> Vec<SessionId> {
    for (stamp, input) in steps.iter().flatten() {
        post(bench, hub, stamp, input);
    }
    let mut sessions = Vec::new();
    let mut requests = Vec::new();
    for text in texts(hub) {
        let mut event: Value = serde_json::from_str(&text).expect("an event");
        if event["kind"] != "session.started" {
            continue;
        }
        sessions.push(serde_json::from_value(event["session"].clone()).expect("a session"));
        let n = sessions.len();
        event["id"] = Value::String(format!("01b90000-0000-7000-8ffa-{n:012}"));
        event["kind"] = Value::String("model_request.completed".to_owned());
        event["version"] = Value::from(1);
        event["data"] = serde_json::json!({
            "harness_id": format!("r{n}"),
            "model": "fake-model",
            "tokens": { "input": 2000 * n, "output": 800, "cache_read": 0, "cache_write": [] },
            "billing": { "conditions": [], "uses": [] },
        });
        requests.push(event.to_string());
    }
    hub.grow(requests).expect("the log takes the requests");
    sessions
}

/// Has every session of `hub` end and fold: the first tick closes the runs, and the second is past
/// the hold.
fn folds(bench: &Bench, hub: &mut Hub<SqliteStore>) {
    for days in [1, 2] {
        bench.clock.set(after(bench.clock.now(), days * DAY_MS));
        tick(hub);
    }
}

/// What `hub` serves for `target`, its method and its path with its query, to the call that comes with
/// `ready`.
fn served(
    hub: &mut Hub<SqliteStore>,
    (method, target): (&str, &str),
    ready: Ready,
) -> Result<Served, Box<Wanted>> {
    let (host, bearer) = (
        format!("127.0.0.1:{PORT}"),
        format!("Bearer {}", Token::from_bytes([7; 32]).as_str()),
    );
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let since = hub.since_now();
    hub.serve_ready(
        &Request {
            method,
            path,
            query,
            headers: &[("Host", host.as_str()), ("Authorization", bearer.as_str())],
            body: if method == "GET" { b"" } else { b"{}" },
        },
        since,
        None,
        (ready, &UNASKED),
    )
}

/// The answer to the call for `asked` that comes with `ready`, which is whole.
fn called(
    hub: &mut Hub<SqliteStore>,
    asked: (&str, &str),
    ready: Ready,
) -> Result<Value, Box<Wanted>> {
    let Served::Whole(answer) = served(hub, asked, ready)? else {
        panic!("{asked:?} is answered whole");
    };
    Ok(serde_json::from_slice(&answer.body).expect("an answer in JSON"))
}

/// The answer of `hub` to `target`, with `between` run after each read before a call, and how many
/// reads there were.
fn asked_with(
    hub: &mut Hub<SqliteStore>,
    target: &str,
    mut between: impl FnMut(&mut Hub<SqliteStore>),
) -> (Value, usize) {
    let (mut ready, mut rounds) = (Ready::default(), 0);
    loop {
        match called(hub, ("GET", target), ready) {
            Ok(answer) => return (answer, rounds),
            Err(wanted) => ready = wanted.read(),
        }
        rounds += 1;
        assert!(rounds <= ROUNDS, "{target}: the request is answered");
        between(hub);
    }
}

/// The hub of a bench in which the first session of the week folded and the second ended past the
/// hold and did not fold yet, with its bench.
fn one_folded_and_one_ended(word: &str) -> (Bench, Hub<SqliteStore>, Arc<Noted>) {
    let steps = [of_the_step(0), of_the_step(1)];
    let mut bench = Bench::new(word, first_of_the_week());
    let (mut hub, by_calls, _) = watched(&mut bench);
    posted(&bench, &mut hub, &steps[..1]);
    folds(&bench, &mut hub);
    assert_eq!(folded(&hub), 1, "the first session folded");
    let (from, base) = (steps[1][0].0.at.unix_millis(), bench.clock.now());
    let later: Vec<_> = (steps[1].iter())
        .map(|(stamp, input)| {
            let stamp = Stamp {
                at: after(base, stamp.at.unix_millis() - from),
                seed: stamp.seed,
            };
            (stamp, input.clone())
        })
        .collect();
    for (stamp, input) in &later {
        post(&bench, &mut hub, stamp, input);
    }
    bench.clock.set(after(bench.clock.now(), DAY_MS));
    if let Some(waiting) = hub.close_runs() {
        let kept = waiting.kept_now();
        hub.closed(kept);
    }
    bench.clock.set(after(bench.clock.now(), 2 * DAY_MS));
    assert_eq!(folded(&hub), 1, "the second session waits for the tick");
    (bench, hub, by_calls)
}

/// A session that folds after the rows were read and before the call is in the answer: it left
/// memory, and the rows read do not hold it.
#[test]
fn a_session_that_folds_between_the_read_and_the_call_is_in_the_answer() {
    for target in TARGETS {
        let (_bench, mut hub, by_calls) = one_folded_and_one_ended("fold-ready-folds");
        let want = answered_itself(&mut hub, &[format!("GET {target}")])
            .remove(0)
            .2;
        let _ = by_calls.reads();
        let (got, rounds) = asked_with(&mut hub, target, |hub| {
            tick(hub);
            // The fold reads the store too, which is not asked here.
            let _ = by_calls.reads();
        });
        assert_eq!(by_calls.reads(), 0, "{target}: no call reads the store");
        assert_eq!(
            folded(&hub),
            2,
            "{target}: the second session folded between"
        );
        let items = |answer: &Value| {
            let items = answer.get("items").or_else(|| answer.get("rows"));
            items.cloned().unwrap_or_default()
        };
        // The events of this log name no account.
        let empty = target == "/v1/accounts";
        assert_eq!(names_in(&want).is_empty(), empty, "{target}: {want}");
        assert_eq!(items(&got), items(&want), "{target}");
        // Nothing was asked in the second session, so once it folded its lists read the tree of its
        // run after its row: one round more, however many such runs they show.
        let trees = ["/v1/sessions", "/v1/runs", "/v1/agents"].contains(&target);
        assert_eq!(
            rounds,
            2 + usize::from(trees),
            "{target}: the rows are read again after the fold"
        );
    }
}

/// A folded session that goes on after its rows were read is answered from memory, and one that
/// folded again with more by then from its new rows, never from those read before.
#[test]
fn a_session_that_comes_back_between_the_read_and_the_call_is_answered_as_it_stands() {
    let steps = [of_the_step(0), of_the_step(1)];
    for folds_again in [false, true] {
        for target in TARGETS {
            let mut bench = Bench::new("fold-ready-back", first_of_the_week());
            let (mut hub, by_calls, _) = watched(&mut bench);
            posted(&bench, &mut hub, &steps);
            folds(&bench, &mut hub);
            assert_eq!(folded(&hub), 2, "both sessions folded");
            let mut came = false;
            let (got, _) = asked_with(&mut hub, target, |hub| {
                if !core::mem::replace(&mut came, true) {
                    let (stamp, input) = Drawn(0).late(&bench.clock, &steps[..1]);
                    post(&bench, hub, &stamp, &input);
                    assert_eq!(folded(hub), 1, "{target}: the session came back");
                    if folds_again {
                        folds(&bench, hub);
                        assert_eq!(folded(hub), 2, "{target}: it folded again");
                    }
                }
                let _ = by_calls.reads();
            });
            assert!(came, "{target} reads rows before its call");
            assert_eq!(by_calls.reads(), 0, "{target}: no call reads the store");
            let want = rebuilt(&hub, target, bench.clock.now());
            assert_eq!(got, want, "{target}, folded again: {folds_again}");
        }
    }
}

/// Draws numbers from a seed, so that a race that fails is played again.
struct Drawn(u64);

impl Drawn {
    /// A number below `most`.
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut drawn = self.0;
        drawn = (drawn ^ (drawn >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        drawn = (drawn ^ (drawn >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        usize::try_from((drawn ^ (drawn >> 31)) % (most as u64)).expect("a number")
    }

    /// A late hook of one of the sessions `steps`, which brings its group back where it folded.
    fn late(&mut self, clock: &SimulatedClock, steps: &[Vec<(Stamp, String)>]) -> (Stamp, String) {
        let hooks = &steps[self.below(steps.len())];
        let (_, input) = (hooks.iter())
            .find(|(_, input)| input.contains("UserPromptSubmit"))
            .unwrap_or(&hooks[1]);
        let mut seed = [0; 16];
        seed.fill_with(|| u8::try_from(self.below(256)).expect("a byte"));
        let stamp = Stamp {
            at: clock.now(),
            seed,
        };
        (stamp, input.clone())
    }
}

/// Requests whose rows are read before their calls while sessions fold and come back between the
/// two, in an order that is drawn: each answer is that of a hub that never folds, made from the
/// same log at the same time.
#[test]
fn an_answer_raced_by_folds_and_returns_is_that_of_a_rebuild() {
    let steps: Vec<_> = (0..4).map(of_the_step).collect();
    let (mut raced, mut read_again) = ([0; 2], 0);
    for seed in 0..6 {
        let mut drawn = Drawn(seed);
        let mut bench = Bench::new("fold-ready-race", first_of_the_week());
        let (mut hub, _, _) = watched(&mut bench);
        posted(&bench, &mut hub, &steps);
        let mut comes = |hub: &mut Hub<SqliteStore>, drawn: &mut Drawn| {
            let stood = folded(hub);
            match drawn.below(4) {
                0 => {}
                1 => {
                    let (stamp, input) = drawn.late(&bench.clock, &steps);
                    post(&bench, hub, &stamp, &input);
                    raced[0] += usize::from(folded(hub) < stood);
                }
                _ => {
                    bench.clock.set(after(bench.clock.now(), DAY_MS));
                    tick(hub);
                    raced[1] += usize::from(folded(hub) > stood);
                }
            }
        };
        for round in 0..20 {
            let target = TARGETS[drawn.below(TARGETS.len())];
            let (got, rounds) = asked_with(&mut hub, target, |hub| comes(hub, &mut drawn));
            read_again += usize::from(rounds > 1);
            let want = rebuilt(&hub, target, bench.clock.now());
            assert_eq!(got, want, "seed {seed}, round {round}: {target}");
            comes(&mut hub, &mut drawn);
        }
    }
    assert!(
        raced.iter().all(|times| *times > 10) && read_again > 10,
        "sessions came back and folded, and rows were read again: {raced:?}, {read_again}"
    );
}

/// The answer to `target` of a hub that never folds, made from the log of `hub`, at `now`.
fn rebuilt(hub: &Hub<SqliteStore>, target: &str, now: Timestamp) -> Value {
    // The id of the store is drawn at the time of its making.
    let mut bench = Bench::new("fold-ready-rebuilt", first_of_the_week());
    bench.clock.set(now);
    bench.append(&texts(hub));
    let mut whole = bench.hub(false);
    answered(&mut whole, &[format!("GET {target}")]).remove(0).2
}

/// The items or the rows of an answer, each by what names it, in the order of their names.
fn names_in(answer: &Value) -> Vec<String> {
    let items = answer.get("items").or_else(|| answer.get("rows"));
    let mut names: Vec<String> = (items.and_then(Value::as_array).into_iter().flatten())
        .map(|item| {
            let named = ["session", "run", "agent", "key"];
            let named = named.iter().find_map(|name| item.get(*name));
            let named = named.expect("an item is named");
            named.get("id").unwrap_or(named).to_string()
        })
        .collect();
    names.sort();
    names
}

/// While one thread has sessions come back and fold again, through the writer of the store on a
/// thread of its own, others ask as the socket does: every answer holds every session, run and
/// agent once, whether memory held it, the rows that waited or the store. At the end every answer
/// is that of a rebuild.
#[test]
fn no_answer_leaves_out_or_doubles_a_session_that_folds_or_comes_back_beside_it() {
    let steps: Vec<_> = (0..4).map(of_the_step).collect();
    let mut bench = Bench::new("fold-ready-beside", first_of_the_week());
    let (mut hub, _, _) = watched(&mut bench);
    posted(&bench, &mut hub, &steps);
    let running = hub
        .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
        .expect("the writer of the store starts");
    let lists = [
        "/v1/sessions",
        "/v1/runs",
        "/v1/agents",
        "/v1/cost?by=session",
    ];
    let want = lists.map(|target| names_in(&asked_with(&mut hub, target, |_| {}).0));
    assert!(
        want.iter().all(|names| names.len() >= steps.len()),
        "the sessions stand: {want:?}"
    );
    let hub = Arc::new(Mutex::new(hub));
    let over = AtomicBool::new(false);
    let (answers, read_again) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let (mut folds, mut back) = (0, 0);
    std::thread::scope(|threads| {
        for first in 0..2 {
            let (hub, over, want) = (&hub, &over, &want);
            let (answers, read_again) = (&answers, &read_again);
            threads.spawn(move || {
                for n in (first..).step_by(1) {
                    if over.load(Ordering::SeqCst) {
                        return;
                    }
                    let which = n % lists.len();
                    let (mut ready, mut rounds) = (Ready::default(), 0);
                    let answer = loop {
                        let call =
                            |hub: &mut Hub<SqliteStore>| called(hub, ("GET", lists[which]), ready);
                        match with_the_turn(hub, |_| true, call) {
                            Ok(answer) => break answer,
                            Err(wanted) => ready = wanted.read(),
                        }
                        rounds += 1;
                    };
                    assert_eq!(
                        names_in(&answer),
                        want[which],
                        "{}, {rounds} reads",
                        lists[which]
                    );
                    answers.fetch_add(1, Ordering::SeqCst);
                    read_again.fetch_add(usize::from(rounds > 1), Ordering::SeqCst);
                }
            });
        }
        let played = std::panic::catch_unwind(core::panic::AssertUnwindSafe(|| {
            let mut drawn = Drawn(1);
            for _ in 0..60 {
                let stood = folded(&lock(&hub));
                let (stamp, input) = drawn.late(&bench.clock, &steps);
                post_beside(&hub, &stamp, &input);
                back += usize::from(folded(&lock(&hub)) < stood);
                bench.clock.set(after(bench.clock.now(), DAY_MS));
                tick_beside(&hub);
                folds += usize::from(folded(&lock(&hub)) > 0);
            }
        }));
        over.store(true, Ordering::SeqCst);
        if let Err(panic) = played {
            std::panic::resume_unwind(panic);
        }
    });
    let (answers, read_again) = (answers.into_inner(), read_again.into_inner());
    assert!(
        back > 20 && folds > 20 && answers > 50 && read_again > 0,
        "{back} came back, {folds} folds, {answers} answers, {read_again} of them read again"
    );
    let mut hub = Arc::into_inner(hub)
        .expect("the test holds the hub alone")
        .into_inner()
        .expect("the hub");
    for target in TARGETS {
        let (got, _) = asked_with(&mut hub, target, |_| {});
        let want = rebuilt(&hub, target, bench.clock.now());
        assert_eq!(got, want, "{target}, at the end");
    }
    bench.store = Some(running.stop().expect("the writer stops"));
}

/// The tick of the ends as the daemon runs it: the job of each step is waited for with the hub free.
fn tick_beside(hub: &Mutex<Hub<SqliteStore>>) {
    if let Some(waiting) = with_the_turn(hub, |_| true, Hub::close_runs) {
        let kept = waiting.kept_now();
        with_the_turn(hub, |_| true, |hub| hub.closed(kept));
    }
    loop {
        if let Some(waiting) = step_apart(hub) {
            assert!(waiting.kept_now().0.is_ok(), "the rows of a step are kept");
        }
        if !with_the_turn(hub, |_| true, |hub| hub.folds_more()) {
            return;
        }
    }
}

/// A request whose rows change after every read is answered all the same: the call after the last
/// read reads the store itself. So is one whose rows fail to be read before the call, and where the
/// call fails to read them as well, the answer says why.
#[test]
fn a_request_whose_rows_never_stand_is_answered_by_the_last_call() {
    let mut bench = Bench::new("fold-ready-last", first_of_the_week());
    let (mut hub, by_calls, before) = watched(&mut bench);
    posted(&bench, &mut hub, &[of_the_step(0)]);
    folds(&bench, &mut hub);
    for target in TARGETS {
        let want = answered_itself(&mut hub, &[format!("GET {target}")])
            .remove(0)
            .2;
        let _ = by_calls.reads();
        let (got, rounds) = asked_with(&mut hub, target, |hub| {
            let fold = hub.fold.as_ref().expect("the hub folds");
            fold.joined.held().changes += 1;
        });
        assert_eq!((got, rounds), (want.clone(), ROUNDS), "{target}");
        assert!(by_calls.reads() > 0, "{target}: the last call reads itself");

        before.fails.store(true, Ordering::SeqCst);
        let (got, rounds) = asked_with(&mut hub, target, |_| {});
        assert_eq!((got, rounds), (want, 1), "{target}, where the read fails");
        by_calls.fails.store(true, Ordering::SeqCst);
        let (got, _) = asked_with(&mut hub, target, |_| {});
        assert_eq!(got["error"], "internal", "{target}: {got}");
        assert!(
            got.to_string().contains("the disk failed"),
            "{target} says why it is not answered: {got}"
        );
        before.fails.store(false, Ordering::SeqCst);
        by_calls.fails.store(false, Ordering::SeqCst);
    }
}

/// The rows of a store that a test writes while they are read.
#[derive(Clone, Default)]
struct Kept(Arc<Mutex<MemoryFolds>>);

impl FoldedRead for Kept {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        lock(&self.0).page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        lock(&self.0).row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        lock(&self.0).found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        lock(&self.0).group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        lock(&self.0).group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        lock(&self.0).folded()
    }
}

/// The family of the rows that these tests make.
const FAMILY: &str = COSTS;

/// The rows that a read of the costs asks for at a time (`hive_api::server::rows`).
const SCAN: NonZeroUsize = NonZeroUsize::new(1000).expect("a page holds a row");

/// The mark of the rows that these tests make.
fn mark() -> Mark {
    Mark::of("a build", "", "UTC", &[], &[0; 32])
}

/// A time, in milliseconds.
fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis).expect("a time")
}

/// A group of `count` rows at the milliseconds from `from` on.
fn group_of(run: u8, from: i64, count: usize) -> Folded {
    let run = RunId::new(at(from), [run; RANDOM_BYTES]);
    let rows = (0..count)
        .map(|n| {
            let id = Uuid::from_u128(u128::try_from(n).expect("a number") + 1);
            let millis = from + i64::try_from(n).expect("a number");
            let place = Place {
                at: Some(at(millis)),
                id,
            };
            Row {
                run: Some(run),
                data: Some(millis.to_string()),
                ..Row::new(FAMILY, format!("{run} {n}"), place)
            }
        })
        .collect();
    let store = StoreId::from_uuid(Uuid::from_u128(7));
    Folded {
        group: Group::of(run),
        mark: mark(),
        at: Position::new(store, core::num::NonZeroU64::MIN, 0),
        rows,
    }
}

/// The fold of a hub that reads the store `kept`, itself and before its calls, with what is noted of
/// the reads before them.
fn fold_over(kept: &Kept) -> (super::super::Fold<SqliteStore>, Arc<Noted>) {
    let mut bench = Bench::new("fold-ready-rows", at(DAY_MS));
    let (before, noted) = Disk::of(Box::new(kept.clone()));
    let mut hub = bench.hub_by(rows_of::<SqliteStore>, Box::new(kept.clone()));
    hub.read_rows_before_on(Arc::new(before));
    let _ = noted.reads();
    (hub.fold.take().expect("the hub folds"), noted)
}

/// The rows of a page after `after`, at most `limit`, as calls read them, with each read between
/// two calls and `between` after it, and what was read at the end.
fn read_in_calls(
    fold: &super::super::Fold<SqliteStore>,
    page: (Option<Place>, NonZeroUsize),
    ready: Ready,
    between: impl FnMut(),
) -> (Vec<Row>, Ready) {
    read_of(fold, (FAMILY, &Narrow::default()), page, ready, between)
}

/// The same, of a family by a filter.
fn read_of(
    fold: &super::super::Fold<SqliteStore>,
    (family, narrow): (&str, &Narrow),
    (after, limit): (Option<Place>, NonZeroUsize),
    mut ready: Ready,
    mut between: impl FnMut(),
) -> (Vec<Row>, Ready) {
    loop {
        let mut call = Call::with(ready);
        let looking = call.looking(fold).expect("the rows are read before a call");
        let page = looking.page(&mark(), family, Order::OldestFirst, after, narrow, limit);
        let asks = RowsOfCall::missed(looking);
        if !call.wants(Some(fold), asks) {
            return (page.expect("the rows read"), call.ready);
        }
        assert!(page.is_err(), "a page that was not read whole is no page");
        ready = call.wanted().expect("what is to be read").read();
        between();
    }
}

/// The rows that the writer of the store took over between the read and the call, or while they were
/// read, are in the answer: the read saw them neither in the store nor among those that waited.
#[test]
fn rows_that_the_writer_takes_between_the_read_and_the_call_are_read_again() {
    for during in [false, true] {
        let kept = Kept::default();
        let (fold, noted) = fold_over(&kept);
        let (first, second) = (group_of(1, 1_000, 3), group_of(2, 2_000, 3));
        lock(&kept.0)
            .fold(core::slice::from_ref(&first))
            .expect("the store takes the rows");
        (fold.joined.held().rows)
            .fold(core::slice::from_ref(&second))
            .expect("the rows wait");
        let taken = {
            let (kept, second) = (kept.clone(), second.clone());
            let joined = Arc::clone(&fold.joined);
            move || {
                (lock(&kept.0).fold(core::slice::from_ref(&second)))
                    .expect("the store takes the rows");
                let run = second.group.run;
                joined.settled(
                    &mark(),
                    (&BTreeSet::from([run]), &BTreeSet::new()),
                    &[(vec![second], true)],
                );
                assert!(!joined.waits(&mark(), run), "nothing waits");
            }
        };
        let mut between: Option<Box<dyn FnOnce() + Send>> = Some(Box::new(taken));
        if during {
            *lock(&noted.during) = between.take();
        }
        let all = (None, NonZeroUsize::new(100).expect("a limit"));
        let (rows, _) = read_in_calls(&fold, all, Ready::default(), || {
            if let Some(taken) = between.take() {
                taken();
            }
        });
        assert_eq!(noted.reads(), 2, "the rows are read again, while: {during}");
        let want: Vec<Row> = first.rows.into_iter().chain(second.rows).collect();
        assert_eq!(rows, want, "the rows of both groups, while: {during}");
    }
}

/// Rows of a group that came back and folded again between the read and the call are not in the
/// answer: the read saw those of its first fold, and those of the second wait for the writer.
#[test]
fn rows_of_a_group_that_folded_again_are_read_again() {
    let kept = Kept::default();
    let (fold, noted) = fold_over(&kept);
    let first = group_of(1, 1_000, 3);
    let mut again = group_of(1, 1_000, 2);
    for row in &mut again.rows {
        row.key.push_str(" again");
    }
    lock(&kept.0)
        .fold(core::slice::from_ref(&first))
        .expect("the store takes the rows");
    let mut back = true;
    let all = (None, NonZeroUsize::new(100).expect("a limit"));
    let (rows, _) = read_in_calls(&fold, all, Ready::default(), || {
        if core::mem::take(&mut back) {
            let runs = [first.group.run];
            fold.joined.let_go(&runs);
            lock(&kept.0).unfold(&runs).expect("the rows go");
            let mut handed = Handed {
                joined: &fold.joined,
                folded: Vec::new(),
            };
            (handed.fold(core::slice::from_ref(&again))).expect("the group folds");
        }
    });
    assert_eq!(noted.reads(), 2, "the rows are read again");
    assert_eq!(rows, again.rows, "the rows of the second fold alone");
}

/// A family that is read a thousand rows at a time is read to its end between two calls, and every
/// later page of it is there, from any place on; a page of a list is read alone. Past the most
/// bytes that wait for a call, the call reads the rest itself.
#[test]
fn a_family_that_is_read_whole_is_read_between_two_calls() {
    let kept = Kept::default();
    let (fold, before) = fold_over(&kept);
    let group = group_of(1, 1_000, 2 * SCAN.get() + 500);
    lock(&kept.0)
        .fold(core::slice::from_ref(&group))
        .expect("the store takes the rows");
    // The page of a list, however long it is.
    let mut listed = group_of(2, 1_000, 2 * SCAN.get() + 500);
    for row in &mut listed.rows {
        row.family = SESSIONS.to_owned();
    }
    lock(&kept.0)
        .fold(core::slice::from_ref(&listed))
        .expect("the store takes the rows");
    for limit in [51, SCAN.get()] {
        let page = (None, NonZeroUsize::new(limit).expect("a limit"));
        let of = (SESSIONS, &Narrow::default());
        let (rows, _) = read_of(&fold, of, page, Ready::default(), || {});
        assert_eq!(rows, listed.rows[..limit], "the page of a list");
        assert_eq!(before.reads(), 1, "a page of {limit} rows is read alone");
    }

    let (mut ready, mut rounds) = (Ready::default(), 0);
    let (mut after, mut read) = (None, Vec::new());
    loop {
        let (rows, had) = read_in_calls(&fold, (after, SCAN), ready, || rounds += 1);
        ready = had;
        let whole = rows.len() == SCAN.get();
        after = rows.last().map(|row| row.place);
        read.extend(rows);
        if !whole {
            break;
        }
    }
    assert_eq!(read, group.rows, "every row, once");
    assert_eq!(
        (rounds, before.reads()),
        (1, 3),
        "one read between two calls, of three pages"
    );
    // A place between two of the pages, as that of a row that waits for the writer.
    let place = group.rows[1_499].place;
    let (rows, _) = read_in_calls(&fold, (Some(place), SCAN), ready, || {
        panic!("the page is read already")
    });
    assert_eq!(rows, group.rows[1_500..], "the rest from any place on");
    // What was read by one filter is no answer to another.
    let (_, ready) = read_in_calls(&fold, (None, SCAN), Ready::default(), || {});
    let other = Narrow {
        run: Some(listed.group.run),
        ..Narrow::default()
    };
    let (rows, _) = read_of(&fold, (FAMILY, &other), (None, SCAN), ready, || {});
    assert_eq!(rows, [], "no row of the run asked for is of the family");
    // A read from a place on gives no page that starts before it.
    let from = Some(place);
    let (_, ready) = read_in_calls(&fold, (from, SCAN), Ready::default(), || {});
    let (rows, _) = read_in_calls(&fold, (None, SCAN), ready, || {});
    assert_eq!(
        rows,
        group.rows[..1_000],
        "the first page is read by itself"
    );
    let _ = before.reads();

    let mut rounds = 0;
    let (rows, ready) = read_in_calls(&fold, (None, SCAN), Ready::at_most(1), || rounds += 1);
    assert_eq!(
        (rows.len(), rounds, before.reads()),
        (SCAN.get(), 1, 1),
        "one page is kept"
    );
    let next = (rows.last().map(|row| row.place), SCAN);
    let (rows, _) = read_in_calls(&fold, next, ready, || panic!("no more is kept"));
    assert_eq!(
        rows,
        group.rows[1_000..2_000],
        "the call reads the rest itself"
    );
}

/// Rows that wait for the writer stand in the answer in place of those of the store, and between
/// them, as they do where a call reads the store itself.
#[test]
fn the_rows_that_wait_are_joined_to_those_read_before_the_call() {
    let kept = Kept::default();
    let (fold, _) = fold_over(&kept);
    let (stored, waits) = (group_of(1, 1_000, 5), group_of(2, 1_002, 5));
    let mut again = group_of(1, 1_000, 5);
    again.rows[2].data = Some("again".to_owned());
    lock(&kept.0)
        .fold(core::slice::from_ref(&stored))
        .expect("the store takes the rows");
    (fold.joined.held().rows)
        .fold(&[again, waits])
        .expect("the rows wait");
    for limit in [1, 3, 7, 100] {
        let limit = NonZeroUsize::new(limit).expect("a limit");
        let (mut after, mut place) = (None, None);
        loop {
            let itself = (fold.joined)
                .page(
                    &mark(),
                    FAMILY,
                    Order::OldestFirst,
                    after,
                    &Narrow::default(),
                    limit,
                )
                .expect("the rows read");
            let (rows, _) = read_in_calls(&fold, (place, limit), Ready::default(), || {});
            assert_eq!(rows, itself, "limit {limit}, after {after:?}");
            let Some(last) = rows.last() else { break };
            (after, place) = (Some(last.place), Some(last.place));
        }
    }
}

/// All requests together hold no more bytes than they may: with the most held by others, a request
/// keeps what one read gave and its call reads the rest itself, and what it held is given back.
#[test]
fn the_rows_that_wait_for_all_requests_together_are_bounded() {
    let kept = Kept::default();
    let (fold, before) = fold_over(&kept);
    let group = group_of(1, 1_000, 2 * SCAN.get());
    lock(&kept.0)
        .fold(core::slice::from_ref(&group))
        .expect("the store takes the rows");
    let held = || fold.joined.read.load(Ordering::SeqCst);
    let (_, ready) = read_in_calls(&fold, (None, SCAN), Ready::default(), || {});
    let own = held();
    assert!(own > 0, "what was read counts");
    assert_eq!(before.reads(), 3, "the whole family, and that it ended");
    drop(ready);
    assert_eq!(held(), 0, "an answered request holds nothing");

    // A row that is read by its key counts as those of a page do.
    let mut call = Call::with(Ready::default());
    let looking = call
        .looking(&fold)
        .expect("the rows are read before a call");
    let row = looking.row(&mark(), FAMILY, &group.rows[0].key);
    assert!(row.is_err(), "the row was not read before the call");
    let asks = looking.missed();
    assert!(call.wants(Some(&fold), asks), "the row is asked for");
    let ready = call.wanted().expect("what is to be read").read();
    assert!(
        held() > 0,
        "a row read by its key counts: Ready::read in crates/hive/src/daemon/hub/fold/ready.rs"
    );
    drop(ready);
    assert_eq!(held(), 0, "an answered request holds nothing");
    let _ = before.reads();

    fold.joined.read.store(MOST_OF_ALL, Ordering::SeqCst);
    let (rows, ready) = read_in_calls(&fold, (None, SCAN), Ready::default(), || {});
    assert_eq!((rows.len(), before.reads()), (SCAN.get(), 1), "one page");
    let next = (rows.last().map(|row| row.place), SCAN);
    let (rows, ready) = read_in_calls(&fold, next, ready, || panic!("no more is kept"));
    assert_eq!(rows, group.rows[1_000..], "the call reads the rest itself");
    drop(ready);
    assert_eq!(held(), MOST_OF_ALL, "only what others hold");
}

/// What was read before the rows changed goes before the rows are read again, so that no request holds
/// both.
#[test]
fn what_was_read_in_vain_goes_before_the_next_read() {
    let kept = Kept::default();
    let (fold, before) = fold_over(&kept);
    let group = group_of(1, 1_000, 3);
    lock(&kept.0)
        .fold(core::slice::from_ref(&group))
        .expect("the store takes the rows");
    let (_, ready) = read_in_calls(&fold, (None, SCAN), Ready::default(), || {});
    let own = fold.joined.read.load(Ordering::SeqCst);
    assert!(own > 0, "what was read counts");
    fold.joined.held().changes += 1;
    let beside = Arc::new(AtomicUsize::new(usize::MAX));
    let (joined, seen) = (Arc::clone(&fold.joined), Arc::clone(&beside));
    *lock(&before.during) = Some(Box::new(move || {
        seen.store(joined.read.load(Ordering::SeqCst), Ordering::SeqCst);
    }));
    let (rows, _ready) = read_in_calls(&fold, (None, SCAN), ready, || {});
    assert_eq!(rows, group.rows, "the rows are read again");
    assert_eq!(
        (
            beside.load(Ordering::SeqCst),
            fold.joined.read.load(Ordering::SeqCst)
        ),
        (0, own),
        "the bytes held while the rows are read again, and after: Wanted::read in crates/hive/src/daemon/hub/fold/ready.rs"
    );
}

/// A look for a key lets the rows that wait go before it reads the store, so that nobody who needs
/// them waits for the disk.
#[test]
fn a_look_for_a_key_reads_the_store_with_the_rows_that_wait_free() {
    let kept = Kept::default();
    let mut bench = Bench::new("fold-ready-key", at(DAY_MS));
    let (itself, noted) = Disk::of(Box::new(kept.clone()));
    let hub = bench.hub_by(rows_of::<SqliteStore>, Box::new(itself));
    let fold = hub.fold.as_ref().expect("the hub folds");
    let group = group_of(1, 1_000, 1);
    lock(&kept.0)
        .fold(core::slice::from_ref(&group))
        .expect("the store takes the rows");
    // The screen knows no key, so the store is asked for every one.
    *fold.joined.known() = None;
    let free = Arc::new(AtomicBool::new(false));
    let (joined, seen) = (Arc::clone(&fold.joined), Arc::clone(&free));
    *lock(&noted.during) = Some(Box::new(move || {
        seen.store(joined.held.try_lock().is_ok(), Ordering::SeqCst);
    }));
    let found = (fold.joined)
        .found(&Key::Run(group.group.run))
        .expect("the rows read");
    assert_eq!(found.len(), 1, "the store holds the key");
    assert!(
        free.load(Ordering::SeqCst),
        "the rows that wait are free while the store is read: Joined::found in crates/hive/src/daemon/hub/fold.rs"
    );
}

/// A request that the door or its own query refuses reads no row, neither before a call nor in it.
#[test]
fn a_refused_request_reads_no_row() {
    let mut bench = Bench::new("fold-ready-refused", first_of_the_week());
    let (mut hub, by_calls, before) = watched(&mut bench);
    posted(&bench, &mut hub, &[of_the_step(0)]);
    folds(&bench, &mut hub);
    let _ = (by_calls.reads(), before.reads());
    let host = format!("127.0.0.1:{PORT}");
    for (path, query, token, status) in [
        ("/v1/cost", "", 9, 401),
        ("/v1/sessions", "", 9, 401),
        ("/v1/events", "", 9, 401),
        ("/v1/cost", "from=yesterday", 7, 400),
        ("/v1/runs", "limit=0", 7, 400),
        ("/v1/nothing", "", 7, 404),
    ] {
        let bearer = format!("Bearer {}", Token::from_bytes([token; 32]).as_str());
        let answer = hub.handle(&Request {
            method: "GET",
            path,
            query,
            headers: &[("Host", host.as_str()), ("Authorization", bearer.as_str())],
            body: b"",
        });
        assert_eq!(
            (answer.status, by_calls.reads(), before.reads()),
            (status, 0, 0),
            "the status of {path}?{query}, and the reads in its calls and before them"
        );
    }
}

/// A key whose rows go from those that wait to the store is found all along, by the hub itself and
/// by a call that notes what it lacks: the settle counts the key on the screen before the rows that
/// wait go, and a look asks them in the other order.
#[test]
fn a_key_is_found_while_its_rows_go_to_the_store() {
    let kept = Kept::default();
    let (fold, _) = fold_over(&kept);
    let group = group_of(1, 1_000, 1);
    let key = Key::Run(group.group.run);
    lock(&kept.0)
        .fold(core::slice::from_ref(&group))
        .expect("the store takes the rows");
    let gained = Keys {
        gained: vec![Hashes::of(&key)],
        lost: Vec::new(),
    };
    let by_a_call = || {
        let call = Call::with(Ready::default());
        let looking = call
            .looking(&fold)
            .expect("the rows are read before a call");
        let found = looking.found(&key);
        !looking.missed().is_empty() || !found.expect("the rows read").is_empty()
    };
    let by_the_hub = || !(fold.joined.found(&key).expect("the rows read")).is_empty();
    let looks: [&(dyn Fn() -> bool + Sync); 2] = [&by_a_call, &by_the_hub];
    let missed = AtomicUsize::new(0);
    for _ in 0..1_000 {
        // The rows wait, and the screen does not know the key yet.
        *fold.joined.known() = Some(Hashes::from_hashes(Vec::new()));
        (fold.joined.held().rows)
            .fold(core::slice::from_ref(&group))
            .expect("the rows wait");
        let (start, over) = (std::sync::Barrier::new(3), AtomicBool::new(false));
        let (start, over, missed) = (&start, &over, &missed);
        std::thread::scope(|threads| {
            for look in looks {
                threads.spawn(move || {
                    start.wait();
                    while !over.load(Ordering::SeqCst) {
                        missed.fetch_add(usize::from(!look()), Ordering::SeqCst);
                    }
                });
            }
            start.wait();
            fold.joined.count(&gained);
            let written = BTreeSet::from([group.group.run]);
            (fold.joined).settled(&mark(), (&written, &BTreeSet::new()), &[]);
            over.store(true, Ordering::SeqCst);
        });
    }
    assert_eq!(missed.into_inner(), 0, "a folded key is always found");
}

/// What the sums of the budgets read of the lines of cost, those of one folded session and the folded
/// sessions of a run, is the same while the rows wait for the writer, while they stand in the store as
/// well, and once they stand there alone, and so it is where they are read before the call.
#[test]
fn the_costs_of_a_folded_session_are_read_once_wherever_its_rows_stand() {
    let steps = [of_the_step(0), of_the_step(1)];
    let mut bench = Bench::new("fold-ready-costs", first_of_the_week());
    let (mut hub, _, _) = watched(&mut bench);
    let sessions = posted(&bench, &mut hub, &steps);
    folds(&bench, &mut hub);
    assert_eq!(folded(&hub), 2, "both sessions folded");
    let of_hub = hub.rows.as_ref().expect("the hub reads rows");
    let many = NonZeroUsize::new(100).expect("a limit");
    let (every, order) = (Narrow::default(), Order::OldestFirst);
    let rows = (of_hub.folds)
        .page(&of_hub.mark, COSTS, order, None, &every, many)
        .expect("the rows read");
    let runs: BTreeSet<RunId> = rows.iter().filter_map(|row| row.run).collect();
    assert_eq!((sessions.len(), runs.len()), (2, 2), "each has a run");
    let groups: Vec<Folded> = (runs.iter())
        .map(|run| Folded {
            group: Group::of(*run),
            rows: (rows.iter().filter(|row| row.run == Some(*run)).cloned()).collect(),
            ..group_of(1, 1_000, 0)
        })
        .collect();

    let followers = lock(&hub.followers);
    let beside = Beside::of(&followers, &hub.routing, None, None);
    let (node, now) = (hub.installation.node, bench.clock.now());
    let read = |folds: &dyn FoldedRead| {
        let state = Projected {
            rows: Some(Rows {
                folds,
                mark: mark(),
                log: &hub.reader,
                named: &of_hub.named,
            }),
            ..projected(&followers, &hub.projects, &hub.world, node, now, &beside)
        };
        let lines = (sessions.iter()).map(|session| cost_lines_of_session(&state, *session));
        let lines = lines.collect::<Result<Vec<_>, _>>()?;
        let of_runs = runs.iter().map(|run| sessions_of_cost_in(&state, *run));
        Ok::<_, Problem>((lines, of_runs.collect::<Result<Vec<_>, _>>()?))
    };

    for (stored, waits) in [(true, false), (false, true), (true, true)] {
        let kept = Kept::default();
        // It makes a hub of its own, and this one holds the projections of another.
        let (fold, _) = crate::daemon::hub::order::as_another(|| fold_over(&kept));
        if stored {
            let taken = lock(&kept.0).fold(&groups);
            taken.expect("the store takes the rows");
        }
        if waits {
            let taken = fold.joined.held().rows.fold(&groups);
            taken.expect("the rows wait");
        }
        let place = format!("in the store {stored}, waits {waits}");
        let (lines, of_runs) = read(fold.joined.as_ref()).expect("the rows read");
        for (session, lines) in sessions.iter().zip(&lines) {
            assert_eq!(lines.len(), 1, "{place}: its one line, once");
            assert_eq!(lines[0].session, *session, "{place}");
        }
        let named: BTreeSet<SessionId> = of_runs.iter().flatten().copied().collect();
        assert!(of_runs.iter().all(|of| of.len() == 1), "{place}");
        assert_eq!(named, sessions.iter().copied().collect(), "{place}");

        let mut ready = Ready::default();
        let in_a_call = loop {
            let mut call = Call::with(ready);
            let looking = call
                .looking(&fold)
                .expect("the rows are read before a call");
            let gave = read(&looking);
            let asks = RowsOfCall::missed(looking);
            if !call.wants(Some(&fold), asks) {
                break gave.expect("the rows read");
            }
            assert!(gave.is_err(), "{place}: a part of the rows is no answer");
            ready = call.wanted().expect("what is to be read").read();
        };
        assert_eq!(in_a_call, (lines, of_runs), "{place}: read before the call");
    }
}
