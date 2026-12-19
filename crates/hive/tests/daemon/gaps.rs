//! Gap recovery over HTTP: the hooks of the golden log of the skeleton go through the fault proxy
//! of the kit to the daemon, and the tree that the daemon serves after recovery is the tree of the
//! golden log.
//!
//! The kit plays the scenario of `fixtures/skeleton/` on the bench through the dialect of Claude
//! Code and the adapter of `hive-claude`, which gives its golden log byte for byte, and the test
//! keeps the input of each hook that a session of the play said, with the time at which it said
//! it. Each input is a hook as the shim (block B12) hands it over: the input of Claude Code, with
//! a stamp of that time and of a seed of its own (`daemon/stamp.rs`).
//!
//! A case starts a daemon in the process of the test, in a home of its own, on the simulated clock
//! of the kit, and the HTTP link of the fault proxy before it (`hive_testkit::proxy::link::Http`),
//! with a plan of faults drawn for each hook: passed, dropped, repeated, or held until later hooks
//! were taken, so that it comes after them. The test is the client of each hook, as the shim is:
//! it sets the clock to the time of the hook, posts the hook to the proxy on a connection of its
//! own, and sends the next once the proxy took it, so that each hook has the number of its place.
//! A hook whose answer is not `200`, as the `503` or the close without an answer that the proxy
//! gives a hook that it dropped, is kept in the spool of the home under its stamp, as the shim keeps
//! it. The daemon drains the spool (`daemon/spool.rs`), and takes each input once whatever how often
//! it comes (`daemon/taken.rs`). That is the recovery of the gap: no importer of transcripts runs
//! in the daemon yet (block B13), so the spool is the one source that fills a gap over HTTP.
//!
//! Once the proxy ended and the spool is empty, the test reads the runs and the tree of each run
//! that the daemon serves, at a time after the last hook, and holds them to the reference: the
//! same routes asked of the hub of a daemon over a store that holds the golden log, at the same
//! time. The ids that a home makes for itself, of its node, its person and its project for unfiled
//! work, and the workspace of each folder, which is derived from the node, are made by each home
//! on its own, so each is read as its name in both.
//!
//! No test reads the real clock: time comes through the simulated clock of the kit, which the test
//! moves by hand. The bounds of its waits are the timeouts of its sockets and the deadline of the
//! kit (`hive_testkit::runner::process::Deadline`).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::cli::client::read_answer;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::read_api_file;
use hive::daemon::hub::{Hub, Parts, Request};
use hive::daemon::listen::{Bounds, Config, serve_within, start};
use hive::daemon::sources::pause;
use hive::daemon::spool;
use hive::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use hive_adapter::Adapter;
use hive_api::contract::door::{ApiFile, Door, Token};
use hive_api::contract::views::{Installation, One, Page, ProjectView, RunTree, RunView};
use hive_api::server::InstallationFacts;
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, SeededEntropy, SimulatedClock, draw};
use hive_core::id::{NodeId, PersonId, ProjectId, WorkspaceId};
use hive_core::strategy::config;
use hive_core::time::{Duration as Span, Timestamp};
use hive_store::contract::{MemoryStore, StoreId, Writer as _};
use hive_store::ingest::{Home as IngestHome, Ingest};
use hive_testkit::fake::claude::{Claude, HARNESS};
use hive_testkit::fake::dialect::{Dialect, Said, Started, Verdict};
use hive_testkit::fake::engine::{Came, Emitted, Surface, Surfaces};
use hive_testkit::golden::format::GoldenLog;
use hive_testkit::proxy::link::{Dropped, Http};
use hive_testkit::proxy::{Fault, Faults};
use hive_testkit::runner::bench::play_with;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_testkit::scenario::expand::expand;
use hive_testkit::scenario::read::read;
use proptest::collection::vec;
use proptest::prelude::{Just, Strategy, prop_assert, prop_assert_eq, prop_oneof};
use proptest::test_runner::{Config as Cases, TestCaseError, TestRunner};
use serde_json::Value;
use tokio::sync::oneshot;

/// The most that a test waits for each step: a socket and channel timeout, the take of a request
/// by the proxy, and the drain of the spool. A bound far past what a step takes, which only a
/// failure reaches.
const WAIT: Duration = Duration::from_secs(30);

/// How long the drain of the spool waits after a pass before it looks again, and how long the
/// test waits before it looks at the spool again.
const TICK: Duration = Duration::from_millis(20);

/// The cases of the property. Each starts a daemon of its own, which took 0.3 to 1.5 seconds a
/// case on Windows, and up to 15 seconds under Linux on a machine whose every core other builds
/// kept busy: 16 cases keep the test within the bound of three minutes of nextest on a runner of
/// CI. The test holds that they draw each fault.
const CASES: u32 = 16;

/// The project of the home for unfiled work, by its name.
const UNFILED: &str = "unfiled";

/// The port that the door of the hub of the reference is told it listens on: the hub holds no
/// socket.
const REFERENCE_PORT: u16 = 4317;

/// The folder of the skeleton.
fn skeleton() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("skeleton")
}

/// A time some milliseconds after another.
fn later(at: Timestamp, millis: u64) -> Timestamp {
    at.checked_add(Span::from_millis(millis).expect("a duration"))
        .expect("a time")
}

/// A time some milliseconds before another.
fn earlier(at: Timestamp, millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(at.unix_millis() - millis).expect("a time")
}

/// One hook of the play, as the shim hands it over: the input of Claude Code, with its stamp.
#[derive(Clone, Debug)]
struct Hook {
    input: Vec<u8>,
    stamp: Stamp,
}

/// The inputs of the hooks that the sessions of a play said, each with the time at which it was
/// said, in the order that they were said.
type Inputs = Arc<Mutex<Vec<(i64, Vec<u8>)>>>;

/// The dialect of Claude Code, which keeps each input of a hook that a session says, with the
/// time at which it says it.
struct Recording {
    said: Inputs,
}

impl Dialect for Recording {
    fn harness(&self) -> &str {
        Claude.harness()
    }

    fn says(&self, said: &Said<'_>, surfaces: &Surfaces) -> Vec<Emitted> {
        let emitted = Claude.says(said, surfaces);
        let mut kept = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        for one in &emitted {
            if matches!(one.surface, Surface::HookHttp | Surface::HookCommand) {
                kept.push((said.at_ms, one.bytes.clone()));
            }
        }
        emitted
    }

    fn reads(&self, surface: Surface, answer: &[u8]) -> Verdict {
        Claude.reads(surface, answer)
    }

    fn started(&self, args: &[String]) -> Result<Started, String> {
        Claude.started(args)
    }

    fn takes(&self, line: &[u8]) -> Option<Came> {
        Claude.takes(line)
    }
}

/// The hooks of the skeleton in the order that its sessions said them, each stamped with the
/// time at which it was said and a seed of its own, and the golden log, which the play that said
/// them gives byte for byte.
fn hooks_and_log() -> (Vec<Hook>, GoldenLog) {
    let file = skeleton().join("scenario.yaml");
    let text = fs::read_to_string(&file)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
    let scenario = read(&file, &text).unwrap_or_else(|why| panic!("{why}"));
    let plan = expand(&scenario).unwrap_or_else(|why| panic!("the skeleton expands: {why}"));
    let said = Arc::new(Mutex::new(Vec::new()));
    let adapter_of = |harness: &str| -> Arc<dyn Adapter> {
        assert_eq!(
            harness, HARNESS,
            "every session of the skeleton is Claude Code"
        );
        Arc::new(ClaudeCode::observing())
    };
    let kept = Arc::clone(&said);
    let dialect_of = move |harness: &str| -> Box<dyn Dialect> {
        assert_eq!(
            harness, HARNESS,
            "every session of the skeleton is Claude Code"
        );
        Box::new(Recording {
            said: Arc::clone(&kept),
        })
    };
    let played = play_with(&plan, &adapter_of, &dialect_of)
        .unwrap_or_else(|why| panic!("the skeleton plays on the bench: {why}"));
    let log = GoldenLog::read(&skeleton().join("log")).unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(
        played.texts, log.texts,
        "the play whose hooks the test keeps gives the golden log of the skeleton"
    );
    let said = said.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let hooks: Vec<Hook> = said
        .into_iter()
        .zip(1_u8..)
        .map(|((at_ms, input), n)| Hook {
            input,
            stamp: Stamp {
                at: Timestamp::from_unix_millis(at_ms).expect("a time"),
                seed: [n; SEED_BYTES],
            },
        })
        .collect();
    assert!(
        hooks.len() >= 4,
        "the skeleton says the start of its session and the start and the stop of its workers: {} hooks",
        hooks.len()
    );
    assert!(
        hooks
            .windows(2)
            .all(|two| two[0].stamp.at <= two[1].stamp.at),
        "the sessions of the skeleton say their hooks in the order of their times"
    );
    (hooks, log)
}

/// The folders of the sessions of the hooks, as the harness reports them.
fn folders(hooks: &[Hook]) -> BTreeSet<String> {
    hooks
        .iter()
        .filter_map(|hook| {
            let input: Value = serde_json::from_slice(&hook.input).ok()?;
            Some(input.get("cwd")?.as_str()?.to_owned())
        })
        .collect()
}

/// The ids that a home makes for itself, each with the name that stands for it in a tree: its
/// node, its person, its project for unfiled work, and the workspace of each folder, which is
/// derived from the node.
fn made(
    node: NodeId,
    person: PersonId,
    unfiled: ProjectId,
    folders: &BTreeSet<String>,
) -> Vec<(String, String)> {
    let mut made = vec![
        (node.to_string(), "node".to_owned()),
        (person.to_string(), "person".to_owned()),
        (unfiled.to_string(), UNFILED.to_owned()),
    ];
    made.extend(folders.iter().map(|folder| {
        let workspace = WorkspaceId::derived(node, folder);
        (workspace.to_string(), format!("workspace {folder}"))
    }));
    made
}

/// The runs that a daemon serves, each with its tree, in the order of the ids of the runs, as
/// JSON in which each id that the home made stands as its name.
fn tree_of(mut get: impl FnMut(&str) -> Vec<u8>, made: &[(String, String)]) -> Vec<Value> {
    let runs: Page<RunView> =
        serde_json::from_slice(&get("/v1/runs")).expect("the runs are a page of runs");
    let mut trees: Vec<(String, Value)> = runs
        .items
        .iter()
        .map(|run| {
            let id = run.run.id;
            let tree: One<RunTree> = serde_json::from_slice(&get(&format!("/v1/runs/{id}/tree")))
                .expect("the tree of a run is one tree");
            let mut text = serde_json::to_string(&tree.item).expect("a tree is written as JSON");
            for (id, name) in made {
                text = text.replace(id.as_str(), name);
            }
            let tree = serde_json::from_str(&text).expect("a tree reads as JSON");
            (id.to_string(), tree)
        })
        .collect();
    trees.sort_by(|one, other| one.0.cmp(&other.0));
    trees.into_iter().map(|(_, tree)| tree).collect()
}

/// The reference: the runs and their trees that the hub of a daemon serves at `at` over a store
/// that holds the whole golden log, as `hive tree` asks for them.
fn reference(log: &GoldenLog, at: Timestamp, folders: &BTreeSet<String>) -> Vec<Value> {
    let clock = Arc::new(SimulatedClock::new(at));
    let entropy = Arc::new(SeededEntropy::new(7));
    let drawn = draw(clock.as_ref(), entropy.as_ref()).expect("a seeded draw");
    let mut store = MemoryStore::new(StoreId::new(drawn));
    store
        .append(log.texts.clone())
        .unwrap_or_else(|why| panic!("the store takes the golden log: {why}"));
    let facts = &log.views.installation;
    let unfiled = log
        .views
        .checkpoints
        .last()
        .and_then(|checkpoint| {
            checkpoint
                .views
                .projects
                .iter()
                .find(|view| view.project.name.as_str() == UNFILED)
        })
        .map(|view| view.project.id)
        .expect("the world of the log has the project for unfiled work");
    let token = Token::from_bytes([7; 32]);
    let bearer = format!("Bearer {}", token.as_str());
    let mut hub = Hub::new(Parts {
        store,
        ingest: Ingest::new(IngestHome {
            node: facts.node,
            person: facts.person,
            unfiled,
        }),
        adapters: Vec::new(),
        door: Door::new(
            REFERENCE_PORT,
            token,
            Actor::Person {
                person: facts.person,
            },
            Vec::new(),
        ),
        installation: InstallationFacts {
            node: facts.node,
            person: facts.person,
            zone: facts.zone.clone(),
        },
        clock,
        entropy,
        // The hub of the reference says nothing: it has no adapter, and so no skip.
        diagnostics: Diagnostics::new().0,
    });
    let host = format!("127.0.0.1:{REFERENCE_PORT}");
    let made = made(facts.node, facts.person, unfiled, folders);
    tree_of(
        |path| {
            let headers = [("Host", host.as_str()), ("Authorization", bearer.as_str())];
            let answer = hub.handle(&Request {
                method: "GET",
                path,
                query: "",
                headers: &headers,
                body: b"",
            });
            assert_eq!(
                answer.status,
                200,
                "GET {path}: {}",
                String::from_utf8_lossy(&answer.body)
            );
            answer.body
        },
        &made,
    )
}

/// Sends a whole request to `address` on a connection of its own, and gives the answer, whole,
/// where one came before the connection closed: the request says `Connection: close`, so the end
/// of the connection ends the answer.
fn exchange(address: SocketAddr, request: &[u8]) -> Option<Vec<u8>> {
    let mut stream = TcpStream::connect(address).ok()?;
    stream.set_read_timeout(Some(WAIT)).ok()?;
    stream.set_write_timeout(Some(WAIT)).ok()?;
    stream.write_all(request).ok()?;
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).ok()?;
    Some(answer)
}

/// A daemon of a case, serving on a thread of the test, on the simulated clock of the case.
struct Serving {
    home: Home,
    file: ApiFile,
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// A daemon started at `at` in a home of its own, on `clock` and seeded randomness, whose
    /// drain looks at the spool every [`TICK`].
    fn start(clock: &Arc<SimulatedClock>, at: Timestamp) -> Self {
        let home = Home::new("gaps").expect("a home of the test");
        hive::daemon::kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        let started = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::clone(clock) as Arc<dyn Clock>,
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve_within(
                started,
                async move {
                    let _ = stops.await;
                },
                Bounds {
                    spool: TICK,
                    ..Bounds::DAEMON
                },
            );
            let _ = ended.send(served);
        });
        Self {
            home,
            file,
            stop: Some(stop),
            end,
        }
    }

    /// The address of the daemon.
    fn address(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.file.port))
    }

    /// The head of a request to the daemon up to its credential, which closes its connection after
    /// the answer, with `more` lines after it and a body of `length` bytes. It names the daemon's
    /// own port as its host, so it passes the door however it reaches the daemon.
    fn head(&self, method: &str, target: &str, more: &str, length: usize) -> String {
        format!(
            "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n{more}Content-Length: {length}\r\n\r\n",
            self.file.port,
            self.file.token.as_str()
        )
    }

    /// The request of a hook, with its stamp, as the shim posts it.
    fn hook(&self, hook: &Hook) -> Vec<u8> {
        let more = format!(
            "Content-Type: application/json\r\n{STAMP}: {}\r\n",
            hook.stamp.text()
        );
        let mut request = self
            .head(
                "POST",
                &format!("/hooks/{HARNESS}"),
                &more,
                hook.input.len(),
            )
            .into_bytes();
        request.extend_from_slice(&hook.input);
        request
    }

    /// The body of the answer to `GET path`, asked of the daemon itself, which must be `200`.
    fn get(&self, path: &str) -> Vec<u8> {
        let answer = exchange(self.address(), self.head("GET", path, "", 0).as_bytes())
            .unwrap_or_else(|| panic!("GET {path} is answered"));
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "the answer to GET {path} reads: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        assert_eq!(
            answered.status,
            200,
            "GET {path}: {}",
            String::from_utf8_lossy(&answered.body)
        );
        answered.body
    }

    /// The runs that the daemon serves, each with its tree, with the ids that its home made named.
    fn tree(&self, folders: &BTreeSet<String>) -> Vec<Value> {
        let installation: Installation =
            serde_json::from_slice(&self.get("/v1/installation")).expect("the installation");
        let projects: Page<ProjectView> =
            serde_json::from_slice(&self.get("/v1/projects")).expect("a page of projects");
        let unfiled = projects
            .items
            .iter()
            .find(|view| view.project.name.as_str() == UNFILED)
            .map(|view| view.project.id)
            .expect("the home has the project for unfiled work");
        let made = made(installation.node, installation.person, unfiled, folders);
        tree_of(|path| self.get(path), &made)
    }

    /// How many hooks wait in the spool of the home, once the passes of the drain have emptied it
    /// or [`WAIT`] went by.
    fn drained(&self) -> usize {
        let emptied = Deadline::after(WAIT);
        loop {
            let left = spool::waiting(self.home.folder())
                .map(|hooks| hooks.len())
                .unwrap_or_else(|why| panic!("the spool reads: {why}"));
            if left == 0 || emptied.passed() {
                return left;
            }
            pause(TICK);
        }
    }
}

impl Drop for Serving {
    /// Stops the daemon, and waits within [`WAIT`] until its serving ended well, before its home
    /// is removed: also where a case failed, so that the next case finds no daemon of this one.
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        let ended = self.end.recv_timeout(WAIT);
        if !thread::panicking() {
            ended
                .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
                .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
        }
    }
}

/// Posts one hook through the proxy at `address`, as the shim does, and keeps it in the spool of
/// `home` under its stamp where its answer is not `200`. Gives the status of its answer, where one
/// came.
fn hand_over(address: SocketAddr, request: &[u8], hook: &Hook, home: &Path) -> Option<u16> {
    let status = exchange(address, request)
        .and_then(|answer| read_answer(&answer))
        .map(|answered| answered.status);
    if status != Some(200) {
        let kept = spool::keep(home, HARNESS, &hook.stamp, &hook.input, &spool::BOUND);
        assert!(
            matches!(kept, Ok(spool::Kept::File(_))),
            "a hook that the daemon did not answer 200 is kept in the spool: {kept:?}"
        );
    }
    status
}

/// The hooks through the proxy with `faults` before a new daemon, and the gap recovered: the
/// tree that the daemon serves at `end` equals `reference`. Gives how many hooks the client kept
/// in the spool.
fn case(
    hooks: &[Hook],
    faults: Faults,
    dropped: Dropped,
    end: Timestamp,
    reference: &[Value],
) -> Result<usize, TestCaseError> {
    let first = hooks.first().expect("a hook").stamp.at;
    let made_at = earlier(first, 60_000);
    let clock = Arc::new(SimulatedClock::new(made_at));
    let daemon = Serving::start(&clock, made_at);
    let proxy = Http::start(
        daemon.address(),
        faults.clone(),
        dropped,
        Arc::clone(&clock) as Arc<dyn Clock>,
    )
    .unwrap_or_else(|why| panic!("the proxy starts: {why}"));
    let mut clients = Vec::new();
    for (n, hook) in (1_u64..).zip(hooks) {
        clock.set(hook.stamp.at);
        let (address, request) = (proxy.address(), daemon.hook(hook));
        let (hook, home) = (hook.clone(), daemon.home.folder().to_owned());
        clients.push(thread::spawn(move || {
            hand_over(address, &request, &hook, &home)
        }));
        assert!(
            proxy.taken_within(n, WAIT),
            "the proxy takes hook {n} within {WAIT:?}"
        );
    }
    // The end of the link delivers what a fault still holds.
    drop(proxy);
    let answers: Vec<Option<u16>> = clients
        .into_iter()
        .map(|client| client.join().expect("a client of a hook ends"))
        .collect();
    clock.set(end);
    let left = daemon.drained();
    let tree = daemon.tree(&folders(hooks));
    drop(daemon);
    prop_assert_eq!(
        &tree,
        &reference.to_vec(),
        "the tree after gap recovery equals the tree of the golden log, with {:?} and {:?}: the answers were {:?}",
        faults,
        dropped,
        answers
    );
    prop_assert!(
        left == 0,
        "the drain empties the spool within {:?}: {} hooks left",
        WAIT,
        left
    );
    Ok(answers
        .iter()
        .filter(|answer| **answer != Some(200))
        .count())
}

/// A plan of faults that names each hook by its number from 1 on, and leaves out those that pass.
fn plan_of(faults: Vec<Fault>) -> Faults {
    Faults(
        (1..)
            .zip(faults)
            .filter(|(_, fault)| *fault != Fault::Pass)
            .collect(),
    )
}

/// Any fault of one hook but a stall, which delays and never drops, repeats or reorders: a pass
/// as often as the other faults together.
fn fault() -> impl Strategy<Value = Fault> {
    prop_oneof![
        3 => Just(Fault::Pass),
        1 => Just(Fault::Drop),
        1 => (1..3_u8).prop_map(Fault::Repeat),
        1 => (1..5_u8).prop_map(Fault::After),
    ]
}

/// The kind of a fault, by name.
fn kind(fault: Fault) -> &'static str {
    match fault {
        Fault::Pass => "pass",
        Fault::Drop => "drop",
        Fault::Repeat(_) => "repeat",
        Fault::After(_) => "after",
        Fault::Stall(_) => "stall",
    }
}

#[test]
fn the_tree_after_gap_recovery_over_http_equals_the_tree_of_the_golden_log() {
    let (hooks, log) = hooks_and_log();
    let end = later(hooks.last().expect("a hook").stamp.at, 1000);
    let reference = reference(&log, end, &folders(&hooks));
    assert!(
        !reference.is_empty(),
        "the golden log of the skeleton has a run"
    );
    // Every hook passes once in its place: the plain path is the reference too.
    let spooled = case(
        &hooks,
        Faults::default(),
        Dropped::Unavailable,
        end,
        &reference,
    )
    .unwrap_or_else(|why| panic!("{why}"));
    assert_eq!(spooled, 0, "no hook is spooled where every hook passes");
    let spooled = RefCell::new(0);
    let drawn = RefCell::new(BTreeSet::new());
    let plans = (
        vec(fault(), hooks.len()),
        prop_oneof![Just(Dropped::Unavailable), Just(Dropped::Closed)],
    );
    let mut runner = TestRunner::new(Cases {
        cases: CASES,
        ..config()
    });
    runner
        .run(&plans, |(faults, dropped)| {
            drawn.borrow_mut().extend(faults.iter().copied().map(kind));
            case(&hooks, plan_of(faults), dropped, end, &reference)
                .map(|kept| *spooled.borrow_mut() += kept)
        })
        .unwrap_or_else(|why| panic!("{why}"));
    assert!(
        spooled.into_inner() > 0,
        "the cases keep hooks in the spool, whose drain recovers the gap"
    );
    let drawn = drawn.into_inner();
    for fault in ["drop", "repeat", "after"] {
        assert!(
            drawn.contains(fault),
            "the cases draw the fault {fault} on some hook: {drawn:?}"
        );
    }
}
