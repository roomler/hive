//! A session that Hive launched and of which the log lost the end, over a whole daemon with its part of the launches: it
//! holds up the yes of the person to the lost event until it goes by itself, and one that runs never goes.

use hive_core::event::Source;
use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId};
use hive_core::id::{AgentId, ExternalId};
use hive_core::name::HarnessName;
use serde_json::{Value, json};

use super::*;
use crate::cli::client::Commanded;
use crate::daemon::launched::keeper::{REACH, Reach};
use crate::daemon::launched::part::{KEPT, SESSIONS};

/// The harness's id of the session, invented.
const OF_THE_HARNESS: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The start of the case.
const T0: i64 = 1_893_456_000_000;
const HOUR: i64 = 60 * 60_000;

const ACCEPT: &str = "/v1/unknown-events/accept";

fn at(after: i64) -> Timestamp {
    Timestamp::from_unix_millis(T0 + after).expect("a time")
}

/// The store of a home while no daemon runs.
fn store_of(home: &TestHome) -> SqliteStore {
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9));
    let made = made.expect("a draw");
    let pause = crate::cli::db::pause();
    let opened = SqliteStore::open(home.folder(), made, &Roots::of_this_process(), pause);
    opened.expect("the store of the home opens").store
}

/// Where the session stands: its run, its agent and itself.
fn stands() -> (RunId, AgentId, SessionId) {
    let harness = HarnessName::try_from("claude-code".to_owned()).expect("a name");
    let id = ExternalId::from_reported(OF_THE_HARNESS).expect("an id");
    (
        RunId::new(at(0), [5; RANDOM_BYTES]),
        AgentId::new(at(0), [6; RANDOM_BYTES]),
        SessionId::derived(&harness, None, &id),
    )
}

/// A home in which Hive launched a session, which started and ended, and whose log lost what the end said.
fn lost_the_end(word: &str) -> TestHome {
    let home = TestHome::new(word).expect("a home of the test");
    stop(started_of(&home, 1, 0).0).expect("the daemon stops");
    let (run, agent, session) = stands();
    let launch = Event::new(EventFields {
        id: EventId::new(at(0), [1; RANDOM_BYTES]),
        at: at(0),
        node: NodeId::new(at(0), [2; RANDOM_BYTES]),
        source: Source::Hive,
        run: Some(run),
        agent: Some(agent),
        session: Some(session),
        turn: None,
        actor: None,
        data: Data::SessionLaunched(Launched {
            rotation: None,
            carry: None,
            continues: None,
        }),
    });
    let launch = serde_json::to_string(&launch.expect("a launch")).expect("JSON");
    let mut store = store_of(&home);
    let made = store.append(vec![launch]).expect("the launch is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store.close().expect("the store closes");
    let (daemon, _) = started_of(&home, 2, 1_000);
    for (point, more) in [
        ("SessionStart", r#""source":"startup""#),
        ("SessionEnd", r#""reason":"other""#),
    ] {
        let hook = format!(
            r#"{{"hook_event_name":"{point}","session_id":"{OF_THE_HARNESS}","cwd":"/work/shop",{more}}}"#
        );
        let (status, _) = asked(&daemon, "POST", "/hooks/claude-code", hook.as_bytes());
        assert_eq!(status, 200, "{point}");
    }
    stop(daemon).expect("the daemon stops");
    let ends = ends(&home);
    let [end] = ends.as_slice() else {
        panic!("one end: {ends:?}");
    };
    let file = home.folder().join(hive_store::sqlite::FILE);
    let mut bytes = fs::read(&file).expect("the file of the store reads");
    let places: Vec<usize> = (bytes.windows(end.len()).enumerate())
        .filter(|(_, part)| *part == end.as_bytes())
        .map(|(at, _)| at)
        .collect();
    assert!(!places.is_empty(), "the text is in the file");
    for at in places {
        bytes[at + end.len() / 2..at + end.len()].fill(0);
    }
    fs::write(&file, &bytes).expect("the file of the store is written");
    home
}

/// The daemon of a home started so long after the start of the case, with the clock that the test moves.
fn started_of(home: &TestHome, seed: u64, after: i64) -> (Started, Arc<SimulatedClock>) {
    let clock = Arc::new(SimulatedClock::new(at(after)));
    let started = started_at(home, Diagnostics::new().0, seed, Arc::clone(&clock));
    (started, clock)
}

/// The texts of the ends of the session that the log of a home holds, while no daemon runs.
fn ends(home: &TestHome) -> Vec<String> {
    let store = store_of(home);
    let most = NonZeroUsize::new(1_000).expect("a page");
    let page = store.reader().read(&Scope::Session(stands().2), None, most);
    let events = page.expect("the log reads").entries;
    let texts = events.iter().filter_map(Entry::event);
    let texts = texts.map(|stored| stored.text.get().to_owned());
    let ends = texts.filter(|text| text.contains(r#""kind":"session.ended""#));
    let ends = ends.filter(|text| !text.contains("row_damaged")).collect();
    store.close().expect("the store closes");
    ends
}

/// A daemon that serves, whose ticks of the ends the test takes.
struct Ticked {
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    clock: Arc<SimulatedClock>,
    client: Client,
    runtime: tokio::runtime::Runtime,
    stop: oneshot::Sender<()>,
    end: mpsc::Receiver<io::Result<()>>,
}

impl Ticked {
    fn new(home: &TestHome, (started, clock): (Started, Arc<SimulatedClock>)) -> Self {
        let hub = Arc::clone(&started.hub);
        let (stop, end) = serving(started);
        let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
        let ticked = Self {
            hub,
            clock,
            client: Client::find(home.folder()).expect("the daemon of the home"),
            runtime,
            stop,
            end,
        };
        let taken = ticked.hub.lock().expect("the hub").spool_taken();
        assert!(
            comes(|| taken.load(std::sync::atomic::Ordering::SeqCst)),
            "the spool is taken"
        );
        ticked.ticks();
        ticked
    }

    fn ticks(&self) {
        self.runtime.block_on(tick_of_the_ends(&self.hub));
    }

    /// The clock moves on to so long after the start of the case.
    fn is(&self, after: i64) {
        self.clock.set(at(after));
        self.ticks();
    }

    /// What the daemon answers to the yes of the person to all that is lost.
    fn accepts(&self) -> Result<Commanded, String> {
        let list = self.client.ask("GET", "/v1/unknown-events", b"", WAIT);
        let list: Value = serde_json::from_slice(&list.expect("a list").body).expect("JSON");
        assert_eq!(list["item"]["held"], 1, "{list}");
        let yes = json!({ "shown": list["item"]["shown"] }).to_string();
        let took = self.client.command(ACCEPT, yes.as_bytes(), WAIT);
        took.map_err(|why| format!("{why:?}"))
    }

    fn stops(self) {
        drop(self.hub);
        stop_serving(self.stop, &self.end);
    }
}

/// The log lost the end of a launched session and Hive starts again. The yes of the person to the lost event is refused, with
/// words that name the session and say that it goes by itself. An hour after the start it goes as lost, and then the yes is taken.
#[test]
fn the_yes_to_a_lost_end_of_a_launched_session_is_taken_once_the_session_went_by_itself() {
    let home = lost_the_end("let-go-yes");
    let folder = home.folder().join(SESSIONS).join(OF_THE_HARNESS);
    fs::create_dir_all(folder).expect("what the part leaves of a session");
    let daemon = Ticked::new(&home, started_of(&home, 3, 30 * HOUR));
    let refused = |when: &str| {
        let answer = daemon.accepts();
        let words = format!("{answer:?}");
        let session = stands().2;
        assert!(
            !words.contains("Accepted") && words.contains(&format!("the session {session}")),
            "{when}: {words}"
        );
        assert!(words.contains("It goes by itself"), "{when}: {words}");
    };
    refused("after the start");
    daemon.is(31 * HOUR - 1);
    refused("within the hour");
    daemon.is(31 * HOUR);
    // The importers look for the first time meanwhile, and until then no session goes.
    let goes = comes(|| {
        daemon.ticks();
        matches!(daemon.accepts(), Ok(Commanded::Accepted(_)))
    });
    assert!(goes, "the yes is refused still: {:?}", daemon.accepts());
    daemon.stops();
    let ends = ends(&home);
    let [end] = ends.as_slice() else {
        panic!("one end: {ends:?}");
    };
    assert!(end.contains(r#""kind":"lost""#), "{end}");
}

/// A process that waits for its input until it is dropped, and does nothing.
struct Idle(std::process::Child);

impl Idle {
    fn new() -> Self {
        let program = if cfg!(windows) { "sort" } else { "cat" };
        let idle = std::process::Command::new(program)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        Self(idle.expect("the system has the program"))
    }
}

impl Drop for Idle {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// The keeper of a launched session takes each connection and says nothing. Whether the part runs yet or not, over two
/// starts of the daemon and for days, the session stays one that runs, and the yes that may be its own is refused.
#[test]
fn a_launched_session_whose_keeper_hangs_never_ends_over_two_starts() {
    let home = lost_the_end("let-go-hangs");
    let folder = home.folder().join(SESSIONS).join(OF_THE_HARNESS);
    fs::create_dir_all(&folder).expect("the folder of the session");
    let silent = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    silent.set_nonblocking(true).expect("a port that waits not");
    let idle = Idle::new();
    let port = silent.local_addr().expect("the port's address").port();
    let (run, agent, session) = stands();
    let held = json!({ "session": OF_THE_HARNESS, "version": "2.1.4", "process": "one" });
    let kept = json!({ "session": session, "run": run, "agent": agent, "reach": held.to_string() });
    let reach = Reach {
        port,
        token: "d4".repeat(32),
        proof: ProofKey::from_bytes([0x3c; 32]),
        keeper: idle.0.id(),
        since: Timestamp::MIN,
    };
    for (name, holds) in [
        (KEPT, kept.to_string()),
        (REACH, serde_json::to_string(&reach).expect("JSON")),
    ] {
        fs::write(folder.join(name), holds).expect("what the home keeps of it");
    }
    for start in [1, 2] {
        let began = start * 100 * HOUR;
        let (started, clock) = started_of(&home, 2 + start.unsigned_abs(), began);
        // The spool is taken and no part runs yet.
        let hub = Arc::clone(&started.hub);
        let taken = hub.lock().expect("the hub").spool_taken();
        taken.store(true, std::sync::atomic::Ordering::SeqCst);
        let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
        for hours in [0, 2] {
            clock.set(at(began + hours * HOUR));
            runtime.block_on(tick_of_the_ends(&hub));
        }
        drop(hub);
        let daemon = Ticked::new(&home, (started, clock));
        let mut asked = None;
        let asks = comes(|| {
            asked = silent.accept().ok();
            asked.is_some()
        });
        assert!(asks, "the part asks the silent keeper");
        for hours in [3, 5, 30, 60] {
            daemon.is(began + hours * HOUR);
        }
        let answer = format!("{:?}", daemon.accepts());
        assert!(answer.contains(&session.to_string()), "{answer}");
        drop(asked);
        daemon.stops();
        assert_eq!(ends(&home), Vec::<String>::new(), "the start {start}");
    }
    drop(idle);
}

/// Launches of a home that let every session go, and that count how often the home is looked at, and how often that is
/// with the lock of the hub held.
struct LetGo {
    hub: std::sync::Weak<Mutex<Hub<MemoryStore>>>,
    looks: std::sync::atomic::AtomicUsize,
    under_the_lock: std::sync::atomic::AtomicUsize,
}

impl crate::daemon::ruled::Launches for LetGo {
    fn version(&self, _: &str, _: &str) -> Option<hive_adapter::HarnessVersion> {
        None
    }

    fn held(&self) -> Option<std::collections::BTreeSet<SessionId>> {
        Some(std::collections::BTreeSet::new())
    }

    fn nothing_kept_of(
        &self,
        sessions: &std::collections::BTreeSet<SessionId>,
    ) -> std::collections::BTreeSet<SessionId> {
        self.looks.fetch_add(1, Ordering::SeqCst);
        let hub = self.hub.upgrade().expect("the hub of the test");
        if matches!(hub.try_lock(), Err(std::sync::TryLockError::WouldBlock)) {
            self.under_the_lock.fetch_add(1, Ordering::SeqCst);
        }
        sessions.clone()
    }
}

/// The step of the tick for a launched session looks into the home and reads the log with no lock of the hub held, since
/// the hooks wait for that lock, and it ends the session.
#[test]
fn a_launched_session_is_asked_about_with_no_lock_of_the_hub_held() {
    let session = stands().2;
    let most = NonZeroUsize::new(1_000).expect("a page");
    // The log of a home that lost the end, for a hub that nobody else asks.
    let home = lost_the_end("let-go-apart");
    let store = store_of(&home);
    let page = store.reader().read(&Scope::All, None, most);
    let events = page.expect("the log reads").entries;
    let texts = events.iter().filter_map(Entry::event);
    let texts: Vec<String> = texts.map(|stored| stored.text.get().to_owned()).collect();
    store.close().expect("the store closes");
    let clock = Arc::new(SimulatedClock::new(at(1_000)));
    let moved = Arc::clone(&clock);
    let hubbed = crate::daemon::hub::testing::hub_with(7, move |mut parts, token| {
        parts.clock = moved;
        parts.store.append(texts).expect("the store takes the log");
        let given = Given {
            token: Some(token),
            ..Given::default()
        };
        Hub::with(parts, given)
    });
    let hub = Arc::new(Mutex::new(hubbed.hub));
    let launches = Arc::new(LetGo {
        hub: Arc::downgrade(&hub),
        looks: std::sync::atomic::AtomicUsize::new(0),
        under_the_lock: std::sync::atomic::AtomicUsize::new(0),
    });
    let known = Arc::clone(&launches) as Arc<dyn crate::daemon::ruled::Launches>;
    hub.lock().expect("the hub").launched_by(known);
    let (reads, held) = Watching::reads_apart_of(&hub);
    let runtime = tokio::runtime::Runtime::new().expect("a runtime of the test");
    for after in [1_000, 1_000 + 24 * HOUR] {
        clock.set(at(after));
        let quiet = hub.lock().expect("the hub").lose_quiet();
        assert!(quiet.is_none(), "the first step ends no launched session");
        assert_eq!(reads.load(Ordering::SeqCst), 0, "nor does it read");
        runtime.block_on(lose_let_go_apart(&hub));
    }
    assert_eq!(launches.looks.load(Ordering::SeqCst), 1, "it was due once");
    assert_eq!(launches.under_the_lock.load(Ordering::SeqCst), 0, "a look");
    assert!(reads.load(Ordering::SeqCst) > 0, "the log was read");
    assert_eq!(held.load(Ordering::SeqCst), 0, "a read");
    let reader = hub.lock().expect("the hub").reader_apart();
    let page = reader.read(&Scope::Session(session), None, most);
    let entries = page.expect("the log reads").entries;
    let texts = entries.iter().filter_map(Entry::event);
    let mut texts = texts.map(|stored| stored.text.get());
    assert!(
        texts.any(|text| text.contains(r#""kind":"lost""#)),
        "it ended"
    );
}
