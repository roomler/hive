//! The tests of the export against a collector on the loopback address: the sample runs of the
//! test kit go out as traces whose span tree equals the run tree, no content and no value of a
//! header reaches a body, and the export neither slows the ingest nor loses a run while the
//! collector cannot be reached.
//!
//! The export runs on the simulated clock, over its own transport to the collector of
//! [`collector`], which checks every post strictly. A test that waits for the export or for the
//! collector waits on a channel or on a condition of the collector, within a bound that only an
//! export that never answers reaches.

mod collector;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::Duration as Bound;

use collector::{Collected, Collector};
use hive_api::export::follow::{PAGE, Seen, take};
use hive_api::export::otlp::http::Http;
use hive_api::export::privacy::Built;
use hive_api::export::settings::{Header, HeaderValue, Sampling, Settings};
use hive_api::export::spans::{Names, Of, span_id};
use hive_api::export::state::{Kept, State};
use hive_api::export::{Exporter, Given, Said, Say, Wake, Woken};
use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::workspace::{self, Folder, System};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Entry, MemoryStore, Reader, Scope, Store, StoreId, Writer};
use hive_store::projections::cost::day::Zone;
use hive_testkit::golden::format::{EVENTS, GoldenLog};
use hive_testkit::golden::samples::Sample;
use sha2::{Digest as _, Sha256};

/// The golden logs of the kit whose runs the export sends: every folder of the kit's folder of
/// golden logs that holds a log, by name and in order, so that a log that the kit adds is read
/// here with no change to this file. Every sample run of the kit is among them.
fn samples() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs of the kit reads")
        .map(|entry| entry.expect("an entry of the folder of the logs").path())
        .filter(|path| path.join(EVENTS).is_file())
        .filter_map(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .collect();
    names.sort();
    for sample in Sample::ALL {
        assert!(
            names.iter().any(|name| name == sample.name()),
            "the sample {} has a golden log",
            sample.name()
        );
    }
    names
}

/// The samples whose runs send no step, each for a reason of its own: `ep-8-plan` is the plan of
/// a run that waits for the answer to one question, with no session, so its tree holds no step.
const NO_STEP: &[&str] = &["ep-8-plan"];

/// The longest wait of a test for the export or the collector, which only an export or a
/// collector that never answers reaches.
const BOUND: Bound = Bound::from_secs(120);

/// The switch-on of the export in the tests: before every sample, so every run goes out.
const SWITCH_ON: &str = "2020-01-01T00:00:00.000Z";

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Invented names of projects and nodes.
struct Named;

impl Names for Named {
    fn project(&self, _: ProjectId) -> Option<String> {
        Some("samples/work".to_owned())
    }

    fn node(&self, _: NodeId) -> Option<String> {
        Some("laptop".to_owned())
    }
}

/// The state of the export, in memory.
#[derive(Clone, Default)]
struct Shelf(Arc<Mutex<Option<Vec<u8>>>>);

impl Kept for Shelf {
    fn load(&mut self) -> io::Result<Option<Vec<u8>>> {
        Ok(lock(&self.0).clone())
    }

    fn save(&mut self, bytes: &[u8]) -> io::Result<()> {
        *lock(&self.0) = Some(bytes.to_vec());
        Ok(())
    }
}

/// What the export said.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<Said>>>);

impl Say for Heard {
    fn say(&mut self, said: &Said) {
        lock(&self.0).push(said.clone());
    }
}

fn at(text: &str) -> Timestamp {
    text.parse().expect("a time")
}

fn seconds(n: u64) -> Duration {
    Duration::from_millis(n * 1000).expect("a duration")
}

/// The texts of a golden log of the kit.
fn sample(name: &str) -> Vec<String> {
    GoldenLog::read(&hive_testkit::golden::logs().join(name))
        .expect("a golden log of the kit")
        .texts
}

fn store(clock: &SimulatedClock) -> MemoryStore {
    MemoryStore::new(StoreId::new(
        draw(clock, &SeededEntropy::new(21)).expect("a seeded source never fails"),
    ))
}

/// What the export of a test is given, with the transport to a collector.
fn given(
    store: &MemoryStore,
    clock: &SimulatedClock,
    collector: &Collector,
    heard: &Heard,
) -> Given {
    Given {
        reader: Box::new(store.reader()),
        clock: Arc::new(clock.clone()),
        settings: Settings {
            endpoint: collector.endpoint(),
            headers: Vec::new(),
            sampling: Sampling::ALL,
            settle: seconds(30),
            interval: seconds(60),
            late: seconds(60),
        },
        kept: Box::new(Shelf::default()),
        names: Box::new(Named),
        prices: hive_testkit::runner::bench::prices(Timestamp::MIN),
        zone: Zone::utc(),
        transport: Box::new(Http::new(
            collector.endpoint(),
            Vec::new(),
            Arc::new(clock.clone()),
        )),
        door: Box::new(Built),
        say: Box::new(heard.clone()),
    }
}

/// The projections of the export, built from what a store holds.
fn seen(store: &MemoryStore) -> Seen {
    let mut seen = Seen::new(
        hive_testkit::runner::bench::prices(Timestamp::MIN),
        Zone::utc(),
    );
    take(&mut seen, &store.reader(), None, PAGE).expect("the store in memory reads");
    seen
}

/// What a span stands for, as the tests compare them.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Is {
    /// A run, by its id.
    Run(String),
    /// An agent, by its id.
    Agent(String),
    /// A session, by its id.
    Session(String),
    /// A model request or a tool call, by the id of its span.
    Step(String),
}

/// What a span that the collector took stands for: by its name, and by the attribute of Hive's
/// that names its id.
fn is(span: &Collected) -> Is {
    let id = |key: &str| {
        span.text(key)
            .unwrap_or_else(|| panic!("the span {} names no {key}", span.name))
            .to_owned()
    };
    if span.name.starts_with("invoke_workflow") {
        Is::Run(id("hive.run.id"))
    } else if span.name.starts_with("invoke_agent") {
        Is::Agent(id("hive.agent.id"))
    } else if span.name.starts_with("session") {
        Is::Session(id("hive.session.id"))
    } else {
        assert!(
            span.name.starts_with("chat") || span.name.starts_with("execute_tool"),
            "a span of a kind that the export does not send: {}",
            span.name
        );
        Is::Step(span.span.clone())
    }
}

/// The pairs of what each span stands for and what its parent stands for, as the collector took
/// them.
fn taken_pairs(spans: &[Collected]) -> BTreeSet<(Is, Option<Is>)> {
    let by_id: BTreeMap<(&str, &str), Is> = spans
        .iter()
        .map(|span| ((span.trace.as_str(), span.span.as_str()), is(span)))
        .collect();
    spans
        .iter()
        .map(|span| {
            let parent = span.parent.as_ref().map(|parent| {
                by_id
                    .get(&(span.trace.as_str(), parent.as_str()))
                    .cloned()
                    .unwrap_or_else(|| panic!("the parent of {} is not in its trace", span.name))
            });
            (is(span), parent)
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The pairs of what each span stands for and what its parent stands for, as the tree and the
/// log give them, by the rules of the trace (`hive_api::export::spans`), written out again here
/// from the tree alone: a run at the root; an agent under its parent agent, else under its run; a
/// session under its agent; a step under the agent of its envelope where that agent is hosted in
/// the step's session, else under its session where the session stands under that agent, else
/// under its agent, else under its run.
fn tree_pairs(store: &MemoryStore) -> BTreeSet<(Is, Option<Is>)> {
    let seen = seen(store);
    let tree = &seen.tree;
    let mut pairs = BTreeSet::new();
    for run in tree.runs() {
        pairs.insert((Is::Run(run.id.to_string()), None));
        let agents = tree.agents(run.id);
        let ids: BTreeSet<AgentId> = agents.iter().map(|node| node.agent.id).collect();
        for node in agents {
            let parent = node
                .agent
                .parent
                .filter(|parent| ids.contains(parent))
                .map_or(Is::Run(run.id.to_string()), |parent| {
                    Is::Agent(parent.to_string())
                });
            pairs.insert((Is::Agent(node.agent.id.to_string()), Some(parent)));
            for session in tree.sessions(node.agent.id) {
                pairs.insert((
                    Is::Session(session.id.to_string()),
                    Some(Is::Agent(node.agent.id.to_string())),
                ));
            }
        }
    }
    let reader = store.reader();
    let mut after = None;
    loop {
        let page = reader
            .read(&Scope::All, after.as_ref(), PAGE)
            .expect("the store in memory reads");
        for stored in page.entries.iter().filter_map(Entry::event) {
            let ReadEvent::Read(event) = &stored.event else {
                continue;
            };
            let of = match stored.stated.kind.as_ref().map(|kind| kind.as_str()) {
                Some("model_request.completed" | "model_request.failed") => {
                    Of::Request(stored.event.id())
                }
                Some("tool.called") => Of::Call(stored.event.id()),
                _ => continue,
            };
            let parent = step_parent(&seen, event.run, event.agent, event.session);
            let Some(parent) = parent else {
                continue;
            };
            pairs.insert((Is::Step(hex(&span_id(of).0)), Some(parent)));
        }
        after = page.until.or(after);
        if !page.more {
            return pairs;
        }
    }
}

/// The parent of a step of the envelope `run`, `agent` and `session`, by the rule of the trace;
/// `None` for a step of a run that the tree does not hold.
fn step_parent(
    seen: &Seen,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
) -> Option<Is> {
    let tree = &seen.tree;
    if let (Some(agent), Some(session)) = (agent, session) {
        let agent = tree.joined(agent);
        if tree.agent(agent).is_some() {
            if tree.host(agent).is_some_and(|host| host.id == session) {
                return Some(Is::Agent(agent.to_string()));
            }
            if tree
                .run_and_agent(session)
                .is_some_and(|(_, standing)| standing == agent)
            {
                return Some(Is::Session(session.to_string()));
            }
        }
    }
    if let Some(agent) = agent.map(|agent| tree.joined(agent))
        && tree.agent(agent).is_some()
    {
        return Some(Is::Agent(agent.to_string()));
    }
    let run = tree.run(run?)?;
    Some(Is::Run(run.id.to_string()))
}

/// What one sample gave: the spans that the collector took, the pairs of the tree, and what the
/// collector refused.
struct Exported {
    name: String,
    spans: Vec<Collected>,
    tree: BTreeSet<(Is, Option<Is>)>,
    faults: Vec<String>,
}

/// Exports each sample, in a store and to a collector of its own, on the simulated clock past
/// the settle: once for the tests that read it.
fn exported() -> &'static [Exported] {
    static EXPORTED: OnceLock<Vec<Exported>> = OnceLock::new();
    EXPORTED.get_or_init(|| {
        samples()
            .into_iter()
            .map(|name| {
                let clock = SimulatedClock::new(at(SWITCH_ON));
                let mut store = store(&clock);
                store
                    .append(sample(&name))
                    .expect("the store in memory appends");
                let collector = Collector::start();
                let heard = Heard::default();
                let mut export = Exporter::start(given(&store, &clock, &collector, &heard))
                    .expect("the export starts");
                export.pass().expect("a pass");
                clock.advance(seconds(30));
                let pass = export.pass().expect("a pass");
                assert!(!pass.sent.is_empty(), "{name}: no run went out");
                Exported {
                    name,
                    spans: collector.spans(),
                    tree: tree_pairs(&store),
                    faults: collector.faults(),
                }
            })
            .collect()
    })
}

/// For every sample run, the spans that the collector took form the tree that the run tree of
/// the log gives: the run, its agents, their sessions and their steps, each under its parent.
#[test]
fn the_span_tree_in_the_collector_equals_the_run_tree_for_every_sample_run() {
    for exported in exported() {
        assert!(
            exported.faults.is_empty(),
            "{}: the collector refused {:?}",
            exported.name,
            exported.faults
        );
        let taken = taken_pairs(&exported.spans);
        let missing: Vec<_> = exported.tree.difference(&taken).collect();
        let more: Vec<_> = taken.difference(&exported.tree).collect();
        assert!(
            missing.is_empty() && more.is_empty(),
            "{}: the span tree differs from the run tree: missing {missing:?}, more {more:?}",
            exported.name
        );
        assert!(
            taken.iter().any(|(is, _)| matches!(is, Is::Step(_)))
                || NO_STEP.contains(&exported.name.as_str()),
            "{}: no step went out",
            exported.name
        );
    }
}

/// Over everything that the collector took of every sample, every span has a parent in its
/// trace but the run's span, which is the one root of each trace and names the trace's run.
#[test]
fn each_trace_in_the_collector_has_the_runs_span_as_its_one_root_and_every_other_span_its_parent() {
    let spans: Vec<&Collected> = exported()
        .iter()
        .flat_map(|exported| &exported.spans)
        .collect();
    assert!(!spans.is_empty());
    let ids: BTreeSet<(&str, &str)> = spans
        .iter()
        .map(|span| (span.trace.as_str(), span.span.as_str()))
        .collect();
    let mut roots: BTreeMap<&str, Vec<&Collected>> = BTreeMap::new();
    for span in &spans {
        match &span.parent {
            Some(parent) => assert!(
                ids.contains(&(span.trace.as_str(), parent.as_str())),
                "the parent of {} {} is not in its trace",
                span.name,
                span.span
            ),
            None => roots.entry(span.trace.as_str()).or_default().push(span),
        }
    }
    let traces: BTreeSet<&str> = spans.iter().map(|span| span.trace.as_str()).collect();
    assert_eq!(roots.len(), traces.len(), "every trace has a root");
    for (trace, roots) in roots {
        assert_eq!(roots.len(), 1, "one root in {trace}");
        let run: RunId = roots[0]
            .text("hive.run.id")
            .expect("the root names its run")
            .parse()
            .expect("the id of a run");
        assert!(roots[0].name.starts_with("invoke_workflow"));
        assert_eq!(hex(run.as_bytes()), trace, "the trace is the run's");
    }
}

/// The text of the body that the brief of every agent of a sample names. The store holds no body
/// in phase 1, where no sanitizer passes one, so the log holds only its reference, and the
/// reference is what the test searches for.
const BRIEF: &[u8] = b"the brief says planted-body-5d17";

/// The marker in the folder of every workspace that a session of a sample works in.
const IN_FOLDER: &str = "planted-folder-c2a4";

/// The marker in the value of a header of the settings.
const IN_HEADER: &str = "planted-header-9b6e";

/// The digest of [`BRIEF`] in hexadecimal, as its reference names it.
fn brief_digest() -> String {
    hex(&Sha256::digest(BRIEF))
}

/// The texts of a sample with markers planted in what the log holds: the brief of every agent is
/// the reference of a body, and the folder of every workspace that a session works in holds a
/// marker. It gives the texts, and how many briefs and folders it planted.
fn planted(name: &str) -> (Vec<String>, usize, usize) {
    let brief = BodyRef::try_from(format!("sha256:{}", brief_digest())).expect("a reference");
    let mut texts = Vec::new();
    let mut briefs = 0;
    let mut workspaces = BTreeMap::new();
    for text in sample(name) {
        let raw = serde_json::value::RawValue::from_string(text.clone()).expect("a text of JSON");
        let Ok(ReadEvent::Read(event)) = ReadEvent::from_text(raw) else {
            texts.push(text);
            continue;
        };
        let mut fields = event.into_fields();
        match &mut fields.data {
            Data::AgentStarted(started) => {
                started.brief = Some(brief.clone());
                briefs += 1;
            }
            Data::SessionStarted(started) => {
                workspaces
                    .entry(started.workspace)
                    .or_insert((fields.at, fields.node));
            }
            _ => {}
        }
        let event = Event::new(fields).expect("the event keeps the rules of its kind");
        texts.push(serde_json::to_string(&event).expect("an event is written as JSON"));
    }
    let folders = workspaces.len();
    for (n, (workspace, (at, node))) in workspaces.into_iter().enumerate() {
        let folder = Folder::new(format!("/work/{IN_FOLDER}/repository")).expect("a folder");
        let data = workspace::Recorded {
            workspace,
            system: System::Linux,
            folder: folder.clone(),
            resolved: Some(folder),
            source: None,
            checkout: None,
            repository: None,
        };
        let mut fields = EventFields {
            id: EventId::new(at, [0x5d, 0x17, 0, 0, 0, 0, 0, 0, 0, n as u8]),
            at,
            node,
            source: Source::Hive,
            run: None,
            agent: None,
            session: None,
            turn: None,
            actor: None,
            data: data.into(),
        };
        if let Some(key) = fields.key() {
            fields.id = EventId::derived(&key);
        }
        let event = Event::new(fields).expect("a record of a workspace");
        texts.push(serde_json::to_string(&event).expect("an event is written as JSON"));
    }
    (texts, briefs, folders)
}

/// Beside every sample, markers planted in the reference of the brief of every agent, in the
/// folder of every workspace and in the value of a header reach no body that the collector takes,
/// traces or metrics: the header goes out as its header of each post and nowhere else, and the
/// export says no marker.
#[test]
fn no_planted_value_and_no_header_value_reaches_the_collector() {
    let mut planted_briefs = 0;
    let mut planted_folders = 0;
    let digest = brief_digest();
    let markers = [digest.as_str(), IN_FOLDER, IN_HEADER];
    for name in samples() {
        // Switched on before the sample, and started after it, so its runs go out and its
        // requests count in the metrics.
        let clock = SimulatedClock::new(at("2031-01-01T00:00:00.000Z"));
        let mut store = store(&clock);
        let (texts, briefs, folders) = planted(&name);
        planted_briefs += briefs;
        planted_folders += folders;
        // A sample with no request has no metric to send.
        let requests = texts
            .iter()
            .any(|text| text.contains(r#""kind":"model_request.completed""#));
        store.append(texts).expect("the store in memory appends");
        let collector = Collector::start();
        let heard = Heard::default();
        let header = Header {
            name: "x-planted".to_owned(),
            value: HeaderValue::Plain(IN_HEADER.to_owned()),
        };
        let shelf = Shelf::default();
        lock(&shelf.0)
            .replace(State::fresh(collector.endpoint().to_string(), at(SWITCH_ON)).to_bytes());
        let mut given = given(&store, &clock, &collector, &heard);
        given.settings.headers = vec![header.clone()];
        given.kept = Box::new(shelf);
        given.transport = Box::new(Http::new(
            collector.endpoint(),
            vec![header],
            Arc::new(clock.clone()),
        ));
        let mut export = Exporter::start(given).expect("the export starts");
        export.pass().expect("a pass");
        clock.advance(seconds(30));
        let sent = export.pass().expect("a pass");
        assert!(!sent.sent.is_empty(), "{name}: no run went out");
        clock.advance(seconds(30));
        let measured = export.pass().expect("a pass");
        assert_eq!(measured.measured, requests, "{name}: the metrics went out");
        let taken = collector.taken();
        assert!(
            collector.faults().is_empty(),
            "{name}: {:?}",
            collector.faults()
        );
        let paths: &[&str] = if requests {
            &["/v1/traces", "/v1/metrics"]
        } else {
            &["/v1/traces"]
        };
        for path in paths {
            assert!(
                taken.iter().any(|post| post.path.ends_with(path)),
                "{name}: nothing was posted to {path}"
            );
        }
        for post in &taken {
            assert_eq!(
                post.header("x-planted"),
                Some(IN_HEADER),
                "{name}: the header goes out"
            );
            let body = String::from_utf8_lossy(&post.body);
            for marker in markers {
                assert!(
                    !body.contains(marker) && !post.path.contains(marker),
                    "{name}: the marker {marker} reached a post to {}",
                    post.path
                );
                assert!(
                    post.headers
                        .iter()
                        .all(|(own, value)| own == "x-planted" || !value.contains(marker)),
                    "{name}: the marker {marker} reached another header"
                );
            }
        }
        let said = format!("{:?}", lock(&heard.0));
        for marker in markers {
            assert!(
                !said.contains(marker),
                "{name}: the export said {marker}: {said}"
            );
        }
    }
    assert!(planted_briefs > 0, "a brief was planted");
    assert!(planted_folders > 0, "a folder was planted");
}

/// A wake that the test drives: it says when the export waits, and wakes it as the test says.
struct Driven {
    waiting: Sender<Option<Timestamp>>,
    commands: Receiver<Woken>,
}

impl Wake for Driven {
    fn wait(&mut self, until: Option<Timestamp>) -> Woken {
        if self.waiting.send(until).is_err() {
            return Woken::Stop;
        }
        self.commands.recv().unwrap_or(Woken::Stop)
    }
}

/// While every post to the collector hangs, a writer appends a whole sample to the log, and every
/// append finishes; once the collector answers again, the export sends the run whole.
#[test]
fn with_the_endpoint_unreachable_the_ingest_goes_on_and_the_export_catches_up_later() {
    let texts = sample("ep-7");
    let (first, rest) = texts.split_at(100);
    let rest = rest.to_vec();
    let clock = SimulatedClock::new(at(SWITCH_ON));
    let mut store = store(&clock);
    let collector = Collector::start();
    collector.hold();
    let heard = Heard::default();
    let export =
        Exporter::start(given(&store, &clock, &collector, &heard)).expect("the export starts");
    let (waiting, waits) = mpsc::channel();
    let (commands, woken) = mpsc::channel();
    let exporting = thread::spawn(move || {
        export.run(&mut Driven {
            waiting,
            commands: woken,
        });
    });
    let idle = || {
        waits
            .recv_timeout(BOUND)
            .expect("the export waits for its next pass")
    };
    idle();

    // The first events of the run, and the settle: the export posts, and the post hangs.
    store
        .append(first.to_vec())
        .expect("the store in memory appends");
    commands.send(Woken::Grown).expect("the export wakes");
    idle();
    clock.advance(seconds(30));
    commands.send(Woken::Due).expect("the export wakes");
    assert!(
        collector.arrived(1, BOUND),
        "the export posts to the collector"
    );

    // The ingest goes on: a writer appends the rest, and finishes, while the post hangs.
    let (written, appended) = mpsc::channel();
    let writer = thread::spawn(move || {
        for chunk in rest.chunks(64) {
            store
                .append(chunk.to_vec())
                .expect("the store in memory appends");
        }
        let _ = written.send(store);
    });
    let store = appended
        .recv_timeout(BOUND)
        .expect("every append finishes while the post hangs");
    writer.join().expect("the writer finishes");
    // The export is still in the post that hangs: it has not come back to wait, which it does
    // once the post ends, answered or not.
    assert!(
        matches!(waits.try_recv(), Err(TryRecvError::Empty)) && collector.taken().is_empty(),
        "every append finished while the post hung"
    );
    let mut whole = self::store(&clock);
    whole
        .append(texts.clone())
        .expect("the store in memory appends");
    assert_eq!(
        store.reader().counts().expect("counts"),
        whole.reader().counts().expect("counts"),
        "the log holds the whole sample"
    );

    // The collector answers again: the export takes the rest, and sends the run whole.
    collector.release();
    idle();
    commands.send(Woken::Grown).expect("the export wakes");
    idle();
    let run = whole_run(&store);
    for _ in 0..8 {
        clock.advance(seconds(60));
        commands.send(Woken::Due).expect("the export wakes");
        idle();
        let spans: BTreeSet<String> = collector
            .spans()
            .into_iter()
            .filter(|span| span.trace == run.0)
            .map(|span| span.span)
            .collect();
        if spans == run.1 {
            break;
        }
    }
    commands.send(Woken::Stop).expect("the export stops");
    exporting.join().expect("the export stops");
    let spans: BTreeSet<String> = collector
        .spans()
        .into_iter()
        .filter(|span| span.trace == run.0)
        .map(|span| span.span)
        .collect();
    assert_eq!(spans, run.1, "the collector holds the whole run");
    assert!(collector.faults().is_empty(), "{:?}", collector.faults());
}

/// The id of the trace of the one run of a store, and the ids of its spans, as the export builds
/// them from the whole log.
fn whole_run(store: &MemoryStore) -> (String, BTreeSet<String>) {
    let seen = seen(store);
    let runs = seen.tree.runs();
    assert_eq!(runs.len(), 1, "one run");
    let trace = hive_api::export::spans::trace(runs[0].id, &seen, &Named).expect("its trace");
    (
        hex(&trace.id.0),
        trace.spans.iter().map(|span| hex(&span.id.0)).collect(),
    )
}
