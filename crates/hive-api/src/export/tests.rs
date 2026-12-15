//! The tests of the exporter, on the simulated clock, with a collector in memory in place of the
//! transport, and the small golden logs of the test kit as the log.

use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{NodeId, ProjectId};
use hive_store::contract::{MemoryStore, Store, StoreId, Writer};
use hive_testkit::golden::format::GoldenLog;
use serde_json::Value;
use uuid::Uuid;

use super::otlp::{Answer, Transport};
use super::privacy::Built;
use super::settings::{Endpoint, Header, HeaderValue, Sampling};
use super::spans::{Of, span_id};
use super::*;

/// What the collector of a test answers to a post.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reply {
    /// An answer with this status.
    Status(u16),
    /// No answer: the connection is refused.
    Nothing,
    /// A status of 200 whose body says that the collector refused this many spans.
    Partly(u64),
}

/// The posts that a collector took, each with its signal.
type Posts = Arc<Mutex<Vec<(Signal, Vec<u8>)>>>;

/// A collector in memory, which the transport of a test posts to.
#[derive(Clone, Default)]
struct Collector {
    /// The posts that it took, with a status of 200.
    taken: Posts,
    /// How many posts came.
    tried: Arc<Mutex<usize>>,
    /// What it answers to the next posts; 200 once the script is done.
    script: Arc<Mutex<VecDeque<Reply>>>,
}

impl Collector {
    fn answer(&self, replies: &[Reply]) {
        lock(&self.script).extend(replies.iter().copied());
    }

    fn tried(&self) -> usize {
        *lock(&self.tried)
    }

    /// The spans of the traces that it took, and forgets them.
    fn spans(&self) -> Vec<Got> {
        let mut taken = lock(&self.taken);
        let (traces, metrics) = core::mem::take(&mut *taken)
            .into_iter()
            .partition::<Vec<_>, _>(|(signal, _)| *signal == Signal::Traces);
        *taken = metrics;
        traces.iter().flat_map(|(_, body)| decoded(body)).collect()
    }

    /// The bodies of the metrics that it took, and forgets them.
    fn metrics(&self) -> Vec<Value> {
        let mut taken = lock(&self.taken);
        let (metrics, traces) = core::mem::take(&mut *taken)
            .into_iter()
            .partition::<Vec<_>, _>(|(signal, _)| *signal == Signal::Metrics);
        *taken = traces;
        metrics
            .iter()
            .map(|(_, body)| serde_json::from_slice(body).expect("a body of JSON"))
            .collect()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().expect("no test panics with the lock")
}

/// The transport of a test.
struct Line(Collector);

impl Transport for Line {
    fn post(&mut self, signal: Signal, body: &[u8]) -> io::Result<Answer> {
        *lock(&self.0.tried) += 1;
        let reply = lock(&self.0.script)
            .pop_front()
            .unwrap_or(Reply::Status(200));
        match reply {
            Reply::Nothing => Err(io::Error::from(io::ErrorKind::ConnectionRefused)),
            Reply::Partly(refused) => {
                lock(&self.0.taken).push((signal, body.to_vec()));
                Ok(Answer {
                    status: 200,
                    retry_after: None,
                    body: format!(r#"{{"partialSuccess":{{"rejectedSpans":"{refused}"}}}}"#)
                        .into_bytes(),
                })
            }
            Reply::Status(status) => {
                if (200..300).contains(&status) {
                    lock(&self.0.taken).push((signal, body.to_vec()));
                }
                Ok(Answer {
                    status,
                    retry_after: None,
                    body: Vec::new(),
                })
            }
        }
    }
}

/// A span as the collector took it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Got {
    trace: String,
    span: String,
    parent: String,
    name: String,
}

fn decoded(body: &[u8]) -> Vec<Got> {
    let body: Value = serde_json::from_slice(body).expect("a body of JSON");
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    body["resourceSpans"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|resource| resource["scopeSpans"].as_array().into_iter().flatten())
        .flat_map(|scope| scope["spans"].as_array().into_iter().flatten())
        .map(|span| Got {
            trace: text(&span["traceId"]),
            span: text(&span["spanId"]),
            parent: text(&span["parentSpanId"]),
            name: text(&span["name"]),
        })
        .collect()
}

/// Where the export of a test keeps its state.
#[derive(Clone, Default)]
struct Shelf(Arc<Mutex<Option<Vec<u8>>>>, Arc<Mutex<bool>>);

impl Shelf {
    fn state(&self) -> State {
        State::read(lock(&self.0).as_deref().expect("a kept state")).expect("a state")
    }

    fn put(&self, bytes: Vec<u8>) {
        *lock(&self.0) = Some(bytes);
    }

    /// Makes every later load and save fail.
    fn break_it(&self) {
        *lock(&self.1) = true;
    }
}

impl state::Kept for Shelf {
    fn load(&mut self) -> io::Result<Option<Vec<u8>>> {
        if *lock(&self.1) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        Ok(lock(&self.0).clone())
    }

    fn save(&mut self, bytes: &[u8]) -> io::Result<()> {
        if *lock(&self.1) {
            return Err(io::Error::from(io::ErrorKind::PermissionDenied));
        }
        *lock(&self.0) = Some(bytes.to_vec());
        Ok(())
    }
}

/// What the export of a test said.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Said>>>);

impl Heard {
    fn all(&self) -> Vec<Said> {
        lock(&self.0).clone()
    }

    fn count(&self, matches: impl Fn(&Said) -> bool) -> usize {
        lock(&self.0).iter().filter(|said| matches(said)).count()
    }
}

impl Say for Heard {
    fn say(&mut self, said: &Said) {
        lock(&self.0).push(said.clone());
    }
}

/// Invented names of projects and nodes.
struct Named;

impl spans::Names for Named {
    fn project(&self, _: ProjectId) -> Option<String> {
        Some("samples/imports".to_owned())
    }

    fn node(&self, _: NodeId) -> Option<String> {
        Some("laptop".to_owned())
    }
}

/// A store, a clock, a collector and the rest of what an export is given.
struct Bench {
    store: MemoryStore,
    clock: SimulatedClock,
    collector: Collector,
    shelf: Shelf,
    heard: Heard,
    settings: Settings,
}

impl Bench {
    fn at(time: &str) -> Self {
        let clock = SimulatedClock::new(at(time));
        let store = MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(21)).expect("a seeded source never fails"),
        ));
        Self {
            store,
            clock,
            collector: Collector::default(),
            shelf: Shelf::default(),
            heard: Heard::default(),
            settings: settings(),
        }
    }

    fn given(&self) -> Given {
        Given {
            reader: Box::new(self.store.reader()),
            clock: Arc::new(self.clock.clone()),
            settings: self.settings.clone(),
            kept: Box::new(self.shelf.clone()),
            names: Box::new(Named),
            prices: hive_testkit::runner::bench::prices(Timestamp::MIN),
            zone: Zone::utc(),
            transport: Box::new(Line(self.collector.clone())),
            door: Box::new(Built),
            say: Box::new(self.heard.clone()),
        }
    }

    fn start(&self) -> Exporter {
        Exporter::start(self.given()).expect("the export starts")
    }

    fn append(&mut self, texts: &[String]) {
        self.store
            .append(texts.to_vec())
            .expect("the store in memory appends");
    }

    fn advance(&self, seconds: u64) {
        self.clock.advance(after(seconds));
    }

    fn now(&self) -> Timestamp {
        self.clock.now()
    }
}

fn settings() -> Settings {
    Settings {
        endpoint: Endpoint {
            host: "127.0.0.1".to_owned(),
            port: 4318,
            path: String::new(),
        },
        headers: Vec::new(),
        sampling: Sampling::ALL,
        settle: after(30),
        interval: after(60),
        late: after(60),
    }
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a time")
}

fn after(seconds: u64) -> Duration {
    Duration::from_millis(seconds * 1000).expect("a duration")
}

/// A time of the clock, `seconds` after `start`.
fn plus(start: Timestamp, seconds: u64) -> Timestamp {
    later(start, after(seconds))
}

/// The texts of a golden log of the test kit.
fn sample(name: &str) -> Vec<String> {
    GoldenLog::read(&hive_testkit::golden::logs().join(name))
        .expect("a golden log of the kit")
        .texts
}

/// The run of the first `run.started` of some texts.
fn run_of(texts: &[String]) -> RunId {
    let start = texts
        .iter()
        .find(|text| text.contains("\"kind\":\"run.started\""))
        .expect("a start of a run");
    let event: Value = serde_json::from_str(start).expect("an event");
    event["run"]
        .as_str()
        .expect("a run")
        .parse()
        .expect("the id of a run")
}

/// The id of the trace of a run, as OTLP writes it.
fn trace_hex(run: RunId) -> String {
    run.as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn span_hex(of: Of) -> String {
    span_id(of)
        .0
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The ids of the spans of the trace of a run as the export builds it now.
fn whole(export: &Exporter, run: RunId) -> BTreeSet<String> {
    trace(run, &export.seen, &Named)
        .expect("a trace of the run")
        .spans
        .iter()
        .map(|span| span.id.0.iter().map(|byte| format!("{byte:02x}")).collect())
        .collect()
}

fn ids(spans: &[Got]) -> BTreeSet<String> {
    spans.iter().map(|got| got.span.clone()).collect()
}

/// A model request of the session of the first request of `texts`, as a text of a new id.
fn another_request(texts: &[String], n: u8) -> String {
    let request = texts
        .iter()
        .find(|text| text.contains("\"kind\":\"model_request.completed\""))
        .expect("a model request");
    let mut event: Value = serde_json::from_str(request).expect("an event");
    event["id"] = Value::from(format!("c1c91e9f-3b94-8142-ae4c-4685b953a6{n:02x}"));
    event["data"]["harness_id"] = Value::from(format!("later-{n}"));
    event.to_string()
}

const NIGHTLY: &str = "nightly-import";

/// The export is given to a thread of its own.
#[test]
fn the_export_moves_to_a_thread_of_its_own() {
    fn sendable<T: Send>() {}
    sendable::<Exporter>();
    sendable::<Given>();
}

/// The run of the sample goes out once no event of it came for the settle, whole, and not before;
/// with no event after, it does not go out again.
#[test]
fn a_run_is_sent_once_no_event_came_for_the_settle() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let mut export = bench.start();
    let start = bench.now();
    bench.append(&texts);
    let pass = export.pass().expect("a pass");
    assert!(pass.read > 0, "the pass read the log");
    assert!(pass.sent.is_empty());
    assert_eq!(pass.next, Some(plus(start, 30)), "the settle comes first");
    bench.advance(29);
    assert!(export.pass().expect("a pass").sent.is_empty());
    assert_eq!(
        bench.collector.tried(),
        0,
        "nothing is posted before the settle"
    );
    bench.advance(1);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let spans = bench.collector.spans();
    assert_eq!(ids(&spans), whole(&export, run), "the run goes out whole");
    assert!(spans.iter().all(|got| got.trace == trace_hex(run)));
    let roots: Vec<&Got> = spans.iter().filter(|got| got.parent.is_empty()).collect();
    assert_eq!(roots.len(), 1, "one root: the run's span");
    assert_eq!(roots[0].span, span_hex(Of::Run(run)));
    for seconds in [30, 30, 30] {
        bench.advance(seconds);
        assert!(export.pass().expect("a pass").sent.is_empty());
    }
    assert!(
        bench.collector.spans().is_empty(),
        "nothing changed, nothing goes out"
    );
}

/// A run whose events keep coming goes out at the interval after the first event that waits,
/// though it never went quiet for the settle; once it is quiet, at the settle.
#[test]
fn a_busy_run_is_sent_at_each_interval() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let mut export = bench.start();
    let start = bench.now();
    let mut chunks = texts.chunks(8);
    let mut sent_at = Vec::new();
    for second in (0..=200).step_by(10) {
        bench.clock.set(plus(start, second));
        if let Some(chunk) = chunks.next() {
            bench.append(chunk);
        }
        let pass = export.pass().expect("a pass");
        if pass.sent.contains(&run) {
            sent_at.push(second);
        }
    }
    // Events every ten seconds from 0 to 150: the first event waits from 0 and goes out at the
    // interval, 60; the next waits from 70 and goes out at 130; the last ones wait from 140, the
    // run is quiet after 150, and they go out at the settle, 180.
    assert_eq!(sent_at, vec![60, 130, 180]);
}

/// After the run went out, the events that come change some of its spans: those go out again
/// under their ids, and the spans that did not change do not.
#[test]
fn only_the_spans_that_changed_are_sent_again_under_the_same_ids() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let (first, rest) = texts.split_at(texts.len() / 2);
    let mut export = bench.start();
    bench.append(first);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let before = bench.collector.spans();
    bench.append(rest);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let again = bench.collector.spans();
    let (before_ids, again_ids) = (ids(&before), ids(&again));
    assert!(
        again_ids.contains(&span_hex(Of::Run(run))),
        "the run's span changed, and goes out again under its id"
    );
    let requests_before: BTreeSet<String> = before
        .iter()
        .filter(|got| got.name.starts_with("chat"))
        .map(|got| got.span.clone())
        .collect();
    assert!(!requests_before.is_empty());
    assert!(
        requests_before.is_disjoint(&again_ids),
        "a request that completed before does not change, and does not go out again"
    );
    for got in &again {
        assert_eq!(got.trace, trace_hex(run), "the same trace");
        if let Some(earlier) = before.iter().find(|earlier| earlier.span == got.span) {
            assert_eq!(earlier.parent, got.parent, "the same parent: {got:?}");
        }
    }
    let union: BTreeSet<String> = before_ids.union(&again_ids).cloned().collect();
    assert_eq!(
        union,
        whole(&export, run),
        "the two together are the whole run"
    );
    bench.advance(30);
    export.pass().expect("a pass");
    assert!(bench.collector.spans().is_empty());
}

/// An ended run that went out whole is forgotten an hour after its last event: an event of it
/// before then sends the spans that changed, and one after sends the run whole again.
#[test]
fn an_ended_run_sent_whole_is_forgotten_after_an_hour_and_sent_whole_again_if_it_changes() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let mut export = bench.start();
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let first = ids(&bench.collector.spans());
    assert_eq!(first, whole(&export, run));

    // Within the hour: the changed spans alone.
    bench.advance(30 * 60);
    bench.append(&[another_request(&texts, 1)]);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let changed = ids(&bench.collector.spans());
    assert!(
        changed.len() < first.len(),
        "{} of {}",
        changed.len(),
        first.len()
    );

    // An hour after its last event: forgotten.
    bench.advance(60 * 60 - 31);
    export.pass().expect("a pass");
    assert!(export.arrivals.watched(run).is_some(), "not an hour yet");
    bench.advance(1);
    export.pass().expect("a pass");
    assert!(export.arrivals.watched(run).is_none(), "forgotten");
    bench.append(&[another_request(&texts, 2)]);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let again = ids(&bench.collector.spans());
    assert_eq!(again, whole(&export, run), "whole again");
    assert!(again.is_superset(&first));
}

/// The export sends from its switch-on: a run that ended before it is not sent, now or when an
/// event of it comes later, and a run that is open is.
#[test]
fn a_run_that_ended_before_the_switch_on_is_not_sent() {
    let mut bench = Bench::at("2030-01-09T09:00:00.000Z");
    let nightly = sample(NIGHTLY);
    let cache = sample("cache");
    bench.append(&nightly);
    bench.append(&cache);
    let mut export = bench.start();
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run_of(&cache)]);
    bench.append(&[another_request(&nightly, 1)]);
    export.pass().expect("a pass");
    bench.advance(30);
    assert!(export.pass().expect("a pass").sent.is_empty());
    let traces: BTreeSet<String> = bench
        .collector
        .spans()
        .into_iter()
        .map(|got| got.trace)
        .collect();
    assert_eq!(traces, [trace_hex(run_of(&cache))].into());
}

/// The sum of a metric of the conventions over every point of the body of a batch of metrics.
fn summed(metrics: &Value, name: &str) -> u64 {
    metrics["resourceMetrics"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|resource| resource["scopeMetrics"].as_array().into_iter().flatten())
        .flat_map(|scope| scope["metrics"].as_array().into_iter().flatten())
        .filter(|metric| metric["name"] == name)
        .flat_map(|metric| metric["sum"]["dataPoints"].as_array().into_iter().flatten())
        .map(|point| {
            point["asInt"]
                .as_str()
                .and_then(|text| text.parse::<u64>().ok())
                .expect("a sum as decimal text")
        })
        .sum()
}

/// The state of an export switched on at `since`, for the endpoint of the tests.
fn switched_on(since: &str) -> Vec<u8> {
    State::fresh("http://127.0.0.1:4318".to_owned(), at(since)).to_bytes()
}

/// A run that sampling leaves out never goes out, and its requests count in the metrics all the
/// same.
#[test]
fn a_run_that_sampling_leaves_out_is_never_sent_and_still_counts_in_the_metrics() {
    // Switched on before the sample, and started again after it: the metrics count the requests
    // whose time stands between the switch-on and now.
    let mut bench = Bench::at("2030-01-08T02:10:00.000Z");
    bench.shelf.put(switched_on("2030-01-08T01:00:00.000Z"));
    bench.settings.sampling = Sampling(0);
    let mut export = bench.start();
    bench.append(&sample(NIGHTLY));
    for _ in 0..4 {
        export.pass().expect("a pass");
        bench.advance(30);
    }
    assert!(bench.collector.spans().is_empty(), "no span of the run");
    let metrics = bench.collector.metrics();
    assert!(!metrics.is_empty(), "the metrics went out");
    let last = metrics.last().expect("a batch of metrics");
    // The output tokens of the sample's 31 requests, as its views count them.
    assert_eq!(
        summed(last, conventions::metric::OUTPUT_TOKENS),
        85_900,
        "{last}"
    );
}

/// A restart sends again the run that the kept state holds as pending, and the runs that events
/// after the kept position touched; it sends no run that the collector took before and that no
/// later event touched.
#[test]
fn a_restart_sends_again_every_run_touched_after_the_kept_position_and_every_pending_run() {
    let mut bench = Bench::at("2020-01-01T00:00:00.000Z");
    let (nightly, cache) = (sample(NIGHTLY), sample("cache"));
    let (permission, moved) = (sample("permission"), sample("project-moved"));
    let mut export = bench.start();
    bench.append(&nightly);
    bench.append(&cache);
    export.pass().expect("a pass");
    bench.advance(30);
    let pass = export.pass().expect("a pass");
    assert_eq!(
        pass.sent.iter().copied().collect::<BTreeSet<_>>(),
        [run_of(&nightly), run_of(&cache)].into()
    );
    bench.append(&permission);
    export.pass().expect("a pass");
    assert_eq!(
        bench.shelf.state().pending,
        [run_of(&permission)].into(),
        "the run that waits is kept as pending"
    );
    drop(export);

    // Events that come while the export is down.
    bench.append(&moved);
    let moved_runs: BTreeSet<RunId> = moved
        .iter()
        .filter(|text| text.contains("\"kind\":\"run.started\""))
        .map(|text| run_of(core::slice::from_ref(text)))
        .collect();
    assert_eq!(moved_runs.len(), 2);
    bench.collector.spans();

    let mut export = bench.start();
    export.pass().expect("a pass");
    bench.advance(30);
    let sent: BTreeSet<RunId> = export.pass().expect("a pass").sent.into_iter().collect();
    let mut expected = moved_runs;
    expected.insert(run_of(&permission));
    assert_eq!(sent, expected);
    let traces: BTreeSet<String> = bench
        .collector
        .spans()
        .into_iter()
        .map(|got| got.trace)
        .collect();
    assert!(!traces.contains(&trace_hex(run_of(&nightly))));
    assert!(!traces.contains(&trace_hex(run_of(&cache))));
    assert!(bench.shelf.state().pending.is_empty());
}

/// A state that the export kept for another endpoint is a fresh start: the time `since` is now,
/// so a run that ended before it is not sent to the new collector, and nothing is said of it.
#[test]
fn a_state_for_another_endpoint_starts_afresh() {
    let mut bench = Bench::at("2030-01-09T09:00:00.000Z");
    let (nightly, cache) = (sample(NIGHTLY), sample("cache"));
    bench.append(&nightly);
    bench.append(&cache);
    let elsewhere = State::fresh(
        "http://127.0.0.1:9999".to_owned(),
        at("2020-01-01T00:00:00.000Z"),
    );
    bench.shelf.put(elsewhere.to_bytes());
    let mut export = bench.start();
    let kept = bench.shelf.state();
    assert_eq!(kept.endpoint, "http://127.0.0.1:4318");
    assert_eq!(kept.since, bench.now(), "a fresh start sends from now");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run_of(&cache)]);
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Afresh { .. })),
        0
    );
}

/// A state that does not read is a fresh start, which the export says once, and it goes on.
#[test]
fn an_unreadable_state_starts_afresh_and_says_so() {
    let mut bench = Bench::at("2030-01-09T09:00:00.000Z");
    bench.shelf.put(b"{\"version\":".to_vec());
    let mut export = bench.start();
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Afresh { .. })),
        1,
        "{:?}",
        bench.heard.all()
    );
    let kept = bench.shelf.state();
    assert_eq!(kept.since, bench.now());
    let cache = sample("cache");
    bench.append(&cache);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run_of(&cache)]);

    // A state that cannot be read at all is no state that does not read: the export says so once,
    // keeps nothing over it, and goes on.
    let mut bench = Bench::at("2030-01-09T09:00:00.000Z");
    bench.shelf.break_it();
    let mut export = bench.start();
    bench.append(&cache);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run_of(&cache)]);
    let heard = bench.heard.all();
    assert!(
        matches!(&heard[..], [Said::On { .. }, Said::Unread { .. }]),
        "{heard:?}"
    );
}

/// A collector that refuses with 401 holds the run: the export says so once, tries again at the
/// longest wait and not before, keeps the run pending, and says that it caught up once the
/// collector takes it.
#[test]
fn a_collector_that_refuses_holds_the_runs_and_says_so_once() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    bench
        .collector
        .answer(&[Reply::Status(401), Reply::Status(401)]);
    // The metrics are due after an hour, so the traces alone are posted here: each signal is held
    // alone.
    bench.settings.interval = after(3600);
    let mut export = bench.start();
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    let pass = export.pass().expect("a pass");
    assert!(pass.sent.is_empty());
    assert_eq!(bench.collector.tried(), 1);
    assert_eq!(
        pass.next,
        Some(plus(bench.now(), 5 * 60)),
        "the longest wait"
    );
    assert_eq!(bench.shelf.state().pending, [run].into());
    bench.advance(5 * 60 - 1);
    export.pass().expect("a pass");
    assert_eq!(bench.collector.tried(), 1, "not before the longest wait");
    bench.advance(1);
    assert!(export.pass().expect("a pass").sent.is_empty());
    assert_eq!(bench.collector.tried(), 2);
    bench.advance(5 * 60);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    assert_eq!(ids(&bench.collector.spans()), whole(&export, run));
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Refused { status: 401, .. })),
        1,
        "{:?}",
        bench.heard.all()
    );
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::CaughtUp { .. })),
        1
    );
    assert!(bench.shelf.state().pending.is_empty());
}

/// A collector that cannot be reached holds the run, with the backoff on the clock of Hive, and
/// the export says that it is behind once.
#[test]
fn a_collector_out_of_reach_is_tried_again_after_the_backoff_and_said_once() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    bench
        .collector
        .answer(&[Reply::Nothing, Reply::Nothing, Reply::Status(503)]);
    let mut export = bench.start();
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    let mut tries = Vec::new();
    let start = bench.now();
    for _ in 0..4 {
        let pass = export.pass().expect("a pass");
        tries.push(bench.collector.tried());
        if pass.sent == vec![run] {
            break;
        }
        bench.clock.set(pass.next.expect("a next pass"));
    }
    assert_eq!(tries, vec![1, 2, 3, 4]);
    // One second, then two, then four.
    assert_eq!(bench.now(), plus(start, 7));
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Behind { .. })),
        1,
        "{:?}",
        bench.heard.all()
    );
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::CaughtUp { .. })),
        1
    );
}

/// A batch that the collector drops for good is said with its count of spans, and its spans do
/// not go out again; a later change sends the spans that changed alone.
#[test]
fn a_dropped_batch_is_said_with_its_count_and_not_sent_again() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    bench.collector.answer(&[Reply::Status(400)]);
    let mut export = bench.start();
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    assert!(export.pass().expect("a pass").sent.is_empty());
    let spans = whole(&export, run).len();
    assert_eq!(
        bench.heard.all().last(),
        Some(&Said::Dropped { status: 400, spans })
    );
    assert!(bench.shelf.state().pending.is_empty());
    bench.advance(30);
    export.pass().expect("a pass");
    assert_eq!(bench.collector.tried(), 1, "not sent again");
    bench.append(&[another_request(&texts, 1)]);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    assert!(ids(&bench.collector.spans()).len() < spans);
}

/// A collector that takes a batch and says that it refused some of its spans is said once, and
/// again only after it took a batch whole.
#[test]
fn a_partial_success_is_said_once_until_a_batch_is_taken_whole() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    bench.collector.answer(&[
        Reply::Partly(2),
        Reply::Partly(3),
        Reply::Status(200),
        Reply::Partly(4),
    ]);
    let mut export = bench.start();
    bench.append(&texts);
    for n in 0..4 {
        if n > 0 {
            bench.append(&[another_request(&texts, n)]);
        }
        export.pass().expect("a pass");
        bench.advance(30);
        assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    }
    let partly: Vec<Said> = bench
        .heard
        .all()
        .into_iter()
        .filter(|said| matches!(said, Said::Partly { .. }))
        .collect();
    assert_eq!(
        partly,
        vec![Said::Partly { refused: 2 }, Said::Partly { refused: 4 }]
    );
}

/// An event that comes again in place of the one held builds the projections again, and the
/// spans that it changed go out again under their ids, and no others.
#[test]
fn a_replaced_event_builds_the_projections_again_and_sends_what_changed() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let mut export = bench.start();
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let before = ids(&bench.collector.spans());

    // The last request of the sample, a millisecond earlier: of one id and one source, the
    // earlier text comes first and replaces the one held.
    let last = texts
        .iter()
        .rfind(|text| text.contains("\"kind\":\"model_request.completed\""))
        .expect("a request");
    let mut event: Value = serde_json::from_str(last).expect("an event");
    let id: Uuid = event["id"]
        .as_str()
        .expect("an id")
        .parse()
        .expect("a UUID");
    let time = at(event["at"].as_str().expect("a time"));
    let earlier = Timestamp::from_unix_millis(time.unix_millis() - 1).expect("a time");
    event["at"] = Value::from(earlier.to_string());
    bench.append(&[event.to_string()]);
    assert_eq!(bench.store.reader().counts().expect("counts").replaced, 1);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let again = ids(&bench.collector.spans());
    assert!(
        again.contains(&span_hex(Of::Request(id))),
        "the request that came again goes out again under its id"
    );
    assert!(again.is_subset(&before), "under the ids it went out under");
    assert!(again.len() < before.len(), "and only what changed");
}

/// The next pass is the earliest of a run coming due, by its settle or its interval, and of the
/// metrics; after a post that was not taken, not before the wait.
#[test]
fn the_next_pass_is_the_earliest_of_the_settle_the_interval_and_the_wait() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let start = bench.now();
    let mut export = bench.start();
    assert_eq!(
        export.pass().expect("a pass").next,
        Some(plus(start, 60)),
        "the metrics alone"
    );
    let mut chunks = texts.chunks(40);
    bench.append(chunks.next().expect("a chunk"));
    assert_eq!(
        export.pass().expect("a pass").next,
        Some(plus(start, 30)),
        "the settle"
    );
    bench.advance(20);
    bench.append(chunks.next().expect("a chunk"));
    assert_eq!(
        export.pass().expect("a pass").next,
        Some(plus(start, 50)),
        "the settle of the later event"
    );
    bench.advance(20);
    bench.append(chunks.next().expect("a chunk"));
    assert_eq!(
        export.pass().expect("a pass").next,
        Some(plus(start, 60)),
        "the interval of the first event that waits, and the metrics"
    );
    bench.advance(20);
    bench.collector.answer(&[Reply::Nothing]);
    let pass = export.pass().expect("a pass");
    assert!(pass.sent.is_empty());
    assert_eq!(pass.next, Some(plus(start, 61)), "the wait of one second");
}

/// The metrics go out at each interval from the time of the switch-on that the state keeps, from
/// that time on, and once for intervals that passed while no pass came.
#[test]
fn metrics_are_sent_at_each_interval_from_the_time_of_the_switch_on() {
    // Switched on before the sample, and started again after it, 25 seconds past an interval.
    let mut bench = Bench::at("2030-01-08T02:05:00.000Z");
    let start = bench.now();
    let since = at("2030-01-08T01:59:35.000Z");
    bench.shelf.put(switched_on("2030-01-08T01:59:35.000Z"));
    let mut export = bench.start();
    bench.append(&sample(NIGHTLY));
    let mut measured = Vec::new();
    for second in [0, 30, 34, 35, 60, 94, 95, 200, 214, 215] {
        bench.clock.set(plus(start, second));
        if export.pass().expect("a pass").measured {
            measured.push(second);
        }
    }
    assert_eq!(measured, vec![35, 95, 200, 215]);
    let metrics = bench.collector.metrics();
    assert_eq!(metrics.len(), 4);
    let nanos = |time: Timestamp| (i128::from(time.unix_millis()) * 1_000_000).to_string();
    for (batch, second) in metrics.iter().zip([35, 95, 200, 215]) {
        let point = &batch["resourceMetrics"][0]["scopeMetrics"][0]["metrics"][0];
        let point = if point["sum"].is_null() {
            &point["histogram"]["dataPoints"][0]
        } else {
            &point["sum"]["dataPoints"][0]
        };
        assert_eq!(
            point["startTimeUnixNano"],
            Value::from(nanos(since)),
            "{batch}"
        );
        assert_eq!(
            point["timeUnixNano"],
            Value::from(nanos(plus(start, second))),
            "{batch}"
        );
    }
}

/// The export says its endpoint at its start, and whether headers go in clear to a host off the
/// node; it never says the value of a header.
#[test]
fn the_export_says_its_endpoint_and_whether_headers_go_in_clear() {
    let header = Header {
        name: "x-scope".to_owned(),
        value: HeaderValue::Plain("value-of-a-test".to_owned()),
    };
    for (host, headers, in_clear) in [
        ("127.0.0.1", vec![header.clone()], false),
        ("localhost", vec![header.clone()], false),
        ("[::1]", vec![header.clone()], false),
        ("collector.example", vec![header.clone()], true),
        ("collector.example", Vec::new(), false),
    ] {
        let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
        bench.settings.endpoint.host = host.to_owned();
        bench.settings.headers = headers;
        bench.start();
        assert_eq!(
            bench.heard.all(),
            vec![Said::On {
                endpoint: format!("http://{host}:4318"),
                names_in_clear: host == "collector.example",
                headers_in_clear: in_clear,
            }]
        );
        assert!(!format!("{:?}", bench.heard.all()).contains("value-of-a-test"));
    }
}

/// A wake of a test: it moves the simulated clock to the time that the export asks for, and says
/// that the daemon stops after some passes.
struct Ticks {
    clock: SimulatedClock,
    left: usize,
    asked: Vec<Option<Timestamp>>,
}

impl Wake for Ticks {
    fn wait(&mut self, until: Option<Timestamp>) -> Woken {
        self.asked.push(until);
        if self.left == 0 {
            return Woken::Stop;
        }
        self.left -= 1;
        if let Some(until) = until {
            self.clock.set(until);
        }
        Woken::Due
    }
}

/// The export runs passes until the daemon stops, each at the time that the one before asked
/// for; a pass that fails is said once, and the next one comes after a wait.
#[test]
fn the_export_runs_until_the_daemon_stops_and_says_a_failure_once() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let start = bench.now();
    let export = bench.start();
    bench.append(&texts);
    let mut wake = Ticks {
        clock: bench.clock.clone(),
        left: 2,
        asked: Vec::new(),
    };
    export.run(&mut wake);
    assert_eq!(
        wake.asked,
        vec![
            Some(plus(start, 30)),
            Some(plus(start, 60)),
            Some(plus(start, 120))
        ]
    );
    assert_eq!(ids(&bench.collector.spans()).len(), {
        let export = bench.start();
        whole(&export, run_of(&texts)).len()
    });

    // A state that cannot be kept fails the passes that change it: said once, and the passes go
    // on after a wait.
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let export = bench.start();
    bench.shelf.break_it();
    bench.append(&texts);
    let mut wake = Ticks {
        clock: bench.clock.clone(),
        left: 3,
        asked: Vec::new(),
    };
    export.run(&mut wake);
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Failed { .. })),
        1,
        "{:?}",
        bench.heard.all()
    );
    assert_eq!(wake.asked.len(), 4);
    assert_eq!(
        wake.asked[0],
        Some(plus(start, 1)),
        "a second after the failure"
    );
}

/// A transport that answers each signal with its own status, as a collector that has a pipeline
/// for one signal alone does: 404 for the path of the other.
struct BySignal {
    traces: u16,
    metrics: u16,
    taken: Posts,
}

impl Transport for BySignal {
    fn post(&mut self, signal: Signal, body: &[u8]) -> io::Result<Answer> {
        let status = match signal {
            Signal::Traces => self.traces,
            Signal::Metrics => self.metrics,
        };
        if (200..300).contains(&status) {
            lock(&self.taken).push((signal, body.to_vec()));
        }
        Ok(Answer {
            status,
            retry_after: None,
            body: Vec::new(),
        })
    }
}

/// An export of the sample nightly-import switched on before it, so that its requests count in the
/// metrics, due at 02:11:00, to a collector that answers each signal with its own status.
fn by_signal(traces: u16, metrics: u16) -> (Bench, Exporter, Posts) {
    let mut bench = Bench::at("2030-01-08T02:10:00.000Z");
    bench.shelf.put(switched_on("2030-01-08T01:00:00.000Z"));
    let taken = Posts::default();
    let mut given = bench.given();
    given.transport = Box::new(BySignal {
        traces,
        metrics,
        taken: Arc::clone(&taken),
    });
    let export = Exporter::start(given).expect("the export starts");
    bench.append(&sample(NIGHTLY));
    (bench, export, taken)
}

/// Review h1, proof 1, turned to the fix (D15): a collector that takes traces alone (404 on
/// `/v1/metrics`) holds back the metrics alone. A changed span goes out at its settle.
#[test]
fn a_collector_without_metrics_holds_back_no_trace() {
    let (mut bench, mut export, _) = by_signal(200, 404);
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let start = bench.now();
    export.pass().expect("a pass");
    bench.clock.set(plus(start, 30));
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    // The metrics are due at 60: the collector refuses them.
    bench.clock.set(plus(start, 60));
    export.pass().expect("a pass");
    // A new event of the run at 61: it is due at its settle, 91.
    bench.clock.set(plus(start, 61));
    bench.append(&[another_request(&texts, 1)]);
    let pass = export.pass().expect("a pass");
    assert_eq!(
        pass.next,
        Some(plus(start, 91)),
        "the settle: Hold in mod.rs"
    );
    bench.clock.set(plus(start, 91));
    assert_eq!(
        export.pass().expect("a pass").sent,
        vec![run],
        "the changed span of the run goes out at its settle, though the collector refused the metrics"
    );
}

/// Review h1, proof 2, turned to the fix (D15): the refusal of the metrics is said once, and the
/// traces that the collector takes meanwhile say nothing of it.
#[test]
fn the_refusal_of_one_signal_is_said_once() {
    let (mut bench, mut export, _) = by_signal(200, 404);
    let texts = sample(NIGHTLY);
    let start = bench.now();
    for (second, extra) in [
        (0, None),
        (30, None),
        (60, None),
        (61, Some(1)),
        (360, None),
        (361, Some(2)),
        (660, None),
        (960, None),
    ] {
        bench.clock.set(plus(start, second));
        if let Some(n) = extra {
            bench.append(&[another_request(&texts, n)]);
        }
        export.pass().expect("a pass");
    }
    let heard = bench.heard.all();
    assert_eq!(
        heard
            .iter()
            .filter(|said| matches!(said, Said::Refused { status: 404, .. }))
            .count(),
        1,
        "{heard:?}"
    );
    assert!(
        heard.contains(&Said::Refused {
            signal: Signal::Metrics,
            status: 404
        }),
        "the signal is named: {heard:?}"
    );
    assert!(
        !heard
            .iter()
            .any(|said| matches!(said, Said::CaughtUp { .. })),
        "{heard:?}"
    );
}

/// Review h1, proof 3, turned to the fix (D15): a collector that takes metrics alone (404 on
/// `/v1/traces`, as the OTLP receiver of a metrics backend answers) gets the metrics while the run
/// is held, as a collector that takes both does.
#[test]
fn a_collector_without_traces_gets_the_metrics() {
    let mut counts = Vec::new();
    for traces in [200, 404] {
        let (bench, mut export, taken) = by_signal(traces, 200);
        let mut pass = export.pass().expect("a pass");
        // An hour of passes or more, each at the time that the one before asked for.
        for _ in 0..40 {
            bench.clock.set(pass.next.expect("a next pass"));
            pass = export.pass().expect("a pass");
        }
        let metrics = lock(&taken)
            .iter()
            .filter(|(signal, _)| *signal == Signal::Metrics)
            .count();
        counts.push((traces, metrics));
    }
    assert!(counts[0].1 > 0, "the control: {counts:?}");
    assert!(
        counts[1].1 > 0,
        "the metrics went out though the collector refuses the traces: (status of traces, batches of metrics taken) {counts:?}"
    );
}

/// A transport whose first posts the stop of the daemon ends, as `Http` ends them: with an error
/// `Interrupted`.
struct Stopped {
    left: usize,
    then: Line,
}

impl Transport for Stopped {
    fn post(&mut self, signal: Signal, body: &[u8]) -> io::Result<Answer> {
        if self.left > 0 {
            self.left -= 1;
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        self.then.post(signal, body)
    }
}

/// Review h1, proof 7, turned to the fix (D21): a post that the stop of the daemon ended is no
/// trouble of the collector. Nothing is said, no wait is set, and the run is sent at the next pass.
#[test]
fn a_post_that_the_stop_ended_is_not_said_and_sets_no_wait() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    let mut given = bench.given();
    given.transport = Box::new(Stopped {
        left: 1,
        then: Line(bench.collector.clone()),
    });
    let mut export = Exporter::start(given).expect("the export starts");
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    let pass = export.pass().expect("a pass");
    assert!(pass.sent.is_empty(), "the stop ended the post");
    assert_eq!(
        pass.next,
        Some(bench.now()),
        "no wait after a post that the stop ended: post in mod.rs"
    );
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
    let heard = bench.heard.all();
    assert!(
        !heard
            .iter()
            .any(|said| matches!(said, Said::Behind { .. } | Said::CaughtUp { .. })),
        "{heard:?}"
    );
}

/// Where the state is kept, with loads that fail first, as a file that another program holds for
/// a moment does; after that it reads and keeps as the shelf does.
#[derive(Clone)]
struct Flaky {
    shelf: Shelf,
    failures: Arc<Mutex<usize>>,
}

impl state::Kept for Flaky {
    fn load(&mut self) -> io::Result<Option<Vec<u8>>> {
        {
            let mut failures = lock(&self.failures);
            if *failures > 0 {
                *failures -= 1;
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
        }
        self.shelf.load()
    }

    fn save(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.shelf.save(bytes)
    }
}

/// Review h1, proof 3, turned to the fix (D17): at least once, across a restart. A run that the
/// kept state holds as pending, and that ended after the switch-on, goes out after a start whose
/// first load failed, as after one whose load read (the control), and the time of the switch-on
/// stays.
#[test]
fn a_state_that_could_not_be_read_once_keeps_the_pending_runs() {
    let nightly = sample(NIGHTLY);
    let run = run_of(&nightly);
    let since = at("2030-01-08T01:00:00.000Z");
    let mut outcomes = Vec::new();
    for failures in [0, 1] {
        let mut bench = Bench::at("2030-01-09T09:00:00.000Z");
        bench.append(&nightly);
        let mut kept = State::fresh("http://127.0.0.1:4318".to_owned(), since);
        kept.pending = [run].into();
        bench.shelf.put(kept.to_bytes());
        let mut given = bench.given();
        given.kept = Box::new(Flaky {
            shelf: bench.shelf.clone(),
            failures: Arc::new(Mutex::new(failures)),
        });
        let mut export = Exporter::start(given).expect("the export starts");
        export.pass().expect("a pass");
        bench.advance(30);
        let sent = export.pass().expect("a pass").sent;
        outcomes.push((failures, sent.contains(&run), bench.shelf.state().since));
    }
    assert_eq!(
        outcomes,
        [(0, true, since), (1, true, since)],
        "(loads that failed, the pending run sent, since as kept): load_again in mod.rs"
    );
}

/// D17: while the load fails, no state is kept over the file and the failure is said once; the
/// export sends from now meanwhile, and once a load reads, from the time that the state holds.
#[test]
fn a_state_that_cannot_be_read_is_kept_over_by_nothing_and_said_once() {
    let mut bench = Bench::at("2030-01-09T09:00:00.000Z");
    let (nightly, cache) = (sample(NIGHTLY), sample("cache"));
    bench.append(&nightly);
    let since = at("2030-01-08T01:00:00.000Z");
    let mut kept = State::fresh("http://127.0.0.1:4318".to_owned(), since);
    kept.pending = [run_of(&nightly)].into();
    let bytes = kept.to_bytes();
    bench.shelf.put(bytes.clone());
    let mut given = bench.given();
    given.kept = Box::new(Flaky {
        shelf: bench.shelf.clone(),
        failures: Arc::new(Mutex::new(3)),
    });
    let mut export = Exporter::start(given).expect("the export starts");
    bench.append(&cache);
    export.pass().expect("a pass");
    bench.advance(30);
    assert_eq!(
        export.pass().expect("a pass").sent,
        vec![run_of(&cache)],
        "the export sends from now while the load fails"
    );
    assert_eq!(
        lock(&bench.shelf.0).clone(),
        Some(bytes),
        "nothing is kept over the state that could not be read: keep in mod.rs"
    );
    bench.advance(30);
    export.pass().expect("a pass");
    assert_eq!(bench.shelf.state().since, since, "the load read");
    bench.advance(30);
    assert_eq!(
        export.pass().expect("a pass").sent,
        vec![run_of(&nightly)],
        "the pending run of the state"
    );
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Unread { .. })),
        1,
        "{:?}",
        bench.heard.all()
    );
    assert_eq!(
        bench
            .heard
            .count(|said| matches!(said, Said::Afresh { .. } | Said::Failed { .. })),
        0
    );
}

/// D23: a time of the switch-on that the state kept after now, as after a clock that went back,
/// is taken as now, and said.
#[test]
fn a_kept_switch_on_after_now_is_taken_as_now_and_said() {
    let bench = Bench::at("2030-01-08T01:00:00.000Z");
    let ahead = at("2030-01-09T01:00:00.000Z");
    bench
        .shelf
        .put(State::fresh("http://127.0.0.1:4318".to_owned(), ahead).to_bytes());
    bench.start();
    assert_eq!(bench.shelf.state().since, bench.now(), "begin in mod.rs");
    assert_eq!(
        bench.heard.all(),
        vec![
            Said::On {
                endpoint: "http://127.0.0.1:4318".to_owned(),
                names_in_clear: false,
                headers_in_clear: false,
            },
            Said::Ahead { since: ahead },
        ]
    );
}

/// D23: a clock that goes back delays a send by one interval at most: each due time that stands
/// more than its own interval after now is lowered to now and that interval.
#[test]
fn a_clock_that_goes_back_delays_a_send_by_one_interval_at_most() {
    let mut bench = Bench::at("2030-01-08T01:00:00.000Z");
    let texts = sample(NIGHTLY);
    let run = run_of(&texts);
    bench.collector.answer(&[Reply::Nothing]);
    let mut export = bench.start();
    bench.append(&texts);
    export.pass().expect("a pass");
    bench.advance(30);
    assert!(
        export.pass().expect("a pass").sent.is_empty(),
        "out of reach"
    );
    // The clock goes back an hour.
    let back = at("2030-01-08T00:00:30.000Z");
    bench.clock.set(back);
    let next = export.pass().expect("a pass").next.expect("a next pass");
    assert!(
        next <= plus(back, 60),
        "the next pass {next} stands within an interval of {back}: rewind in mod.rs"
    );
    bench.clock.set(next);
    assert_eq!(export.pass().expect("a pass").sent, vec![run]);
}

/// Review h2, proof 1, turned to the fix (D9): a run that Hive opened around a session started by
/// hand waits for the report of the lineage of that session before its first send. Where the
/// report, within the bound, joins the session to another, the run is absorbed and leaves no trace
/// of its own, and no span stands in two traces.
#[test]
fn a_run_absorbed_within_the_bound_sends_no_trace_of_its_own() {
    use super::spans::sample::Log;
    let mut bench = Bench::at("2030-01-01T00:00:00.000Z");
    let mut export = bench.start();
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    let second = log.by_hand(100, "second");
    log.request(110, second, "opus-5.5");
    bench.append(&log.texts);
    log.texts.clear();
    export.pass().expect("a pass");
    bench.advance(31);
    export.pass().expect("a pass");
    let mut taken = bench.collector.spans();
    assert!(
        taken.is_empty(),
        "the first sends wait for the lineage: {taken:?}"
    );
    // The report of the lineage of the second session comes within the bound.
    log.session_reported(200, second, (None, None), Some("first"));
    bench.append(&log.texts);
    export.pass().expect("a pass");
    bench.advance(31);
    export.pass().expect("a pass");
    taken.extend(bench.collector.spans());
    let mut traces_of: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for got in &taken {
        traces_of
            .entry(got.span.clone())
            .or_default()
            .insert(got.trace.clone());
    }
    let ghost: Vec<&Got> = taken
        .iter()
        .filter(|got| got.trace == trace_hex(second.run))
        .collect();
    let twice: Vec<(&String, &BTreeSet<String>)> = traces_of
        .iter()
        .filter(|(_, traces)| traces.len() > 1)
        .collect();
    assert!(
        ghost.is_empty() && twice.is_empty(),
        "spans in the trace of the absorbed run: {ghost:?}; spans in two traces: {twice:?}; hold_first_sends in mod.rs"
    );
    assert_eq!(
        traces_of.get(&span_hex(Of::Session(second.session))),
        Some(&[trace_hex(first.run)].into()),
        "the session stands in the trace of the run that absorbed its own"
    );
}

/// D9, past the bound: a run whose lineage is not reported within the bound is sent, and a late
/// absorption leaves the trace that was sent. The session and its steps go out again in the trace
/// of the run that absorbed it, so a backend holds them in two traces, and nothing more goes out in
/// the trace of the absorbed run.
#[test]
fn past_the_bound_a_late_absorption_leaves_the_trace_that_was_sent() {
    use super::spans::sample::Log;
    let mut bench = Bench::at("2030-01-01T00:00:00.000Z");
    let mut export = bench.start();
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    let second = log.by_hand(100, "second");
    log.request(110, second, "opus-5.5");
    bench.append(&log.texts);
    log.texts.clear();
    export.pass().expect("a pass");
    bench.advance(59);
    assert!(
        export.pass().expect("a pass").sent.is_empty(),
        "within the bound"
    );
    bench.advance(1);
    let sent: BTreeSet<RunId> = export.pass().expect("a pass").sent.into_iter().collect();
    assert_eq!(sent, [first.run, second.run].into(), "the bound passed");
    let before = bench.collector.spans();
    let session = span_hex(Of::Session(second.session));
    assert!(
        before
            .iter()
            .any(|got| got.span == session && got.trace == trace_hex(second.run))
    );
    log.session_reported(200, second, (None, None), Some("first"));
    bench.append(&log.texts);
    export.pass().expect("a pass");
    bench.advance(31);
    assert_eq!(export.pass().expect("a pass").sent, vec![first.run]);
    let after = bench.collector.spans();
    assert!(
        after.iter().all(|got| got.trace == trace_hex(first.run)),
        "nothing more in the trace of the absorbed run: {after:?}"
    );
    assert!(
        after
            .iter()
            .any(|got| got.span == session && got.trace == trace_hex(first.run)),
        "the session stands again in the trace of the run that absorbed its own"
    );
}
