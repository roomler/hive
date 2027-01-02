//! What the part does late, after a wait, at another try or on a thread of its own, acts on the process for which it was
//! begun alone ([`Nth`]). Here the next process of a session stands already: its hold, its files and the log stay as they
//! are, whatever comes late of the one before. And no process starts while anything of the last one is at work.

use std::io::{BufRead as _, BufReader};
use std::net::{Ipv4Addr, TcpListener, TcpStream};

use hive_api::contract::proof::{Nonce, ProofKey};
use hive_claude::launch::spawn::Lines;
use hive_core::clock::SimulatedClock;
use hive_core::id::RANDOM_BYTES;
use hive_store::contract::{MemoryStore, Store as _, StoreId};
use hive_testkit::runner::home::Home;

use super::tests::Nothing;
use super::*;
use crate::daemon::hub::NotWritten;
use crate::daemon::inbox::unstopped::Still;
use crate::daemon::launched::keeper::{Reach, Tell, boot, write_tell};
use crate::daemon::live::{Growth, Watch};
use crate::daemon::parts::{Known, Log};
use crate::daemon::served::{Flight, Handing, PartJob};

fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_790_000_000_000).expect("a time")
}

fn event() -> EventId {
    EventId::new(at(), [5; RANDOM_BYTES])
}

/// An intake that counts the lines that it takes.
#[derive(Default)]
struct Counts(AtomicU64);

impl Intake for Counts {
    fn take(&self, _: SessionId, _: Observed) -> io::Result<()> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

/// What a writer does once it is asked for anything.
type Asked = Box<dyn FnOnce() + Send>;

/// A writer that keeps nothing and counts what it is asked for. Before it answers the first time it does `first`.
#[derive(Default)]
struct Writes {
    asked: AtomicU64,
    first: Mutex<Option<Asked>>,
    /// What it heard of a stop that was not carried out: whether that still holds.
    still: Mutex<Option<bool>>,
}

impl Writes {
    fn asked(&self) {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let first = self.first.lock().expect("what it does first").take();
        if let Some(first) = first {
            first();
        }
    }
}

impl Write for Writes {
    fn write(&self, _: PartJob) -> Result<(), NotWritten> {
        self.asked();
        Ok(())
    }

    fn stop_over(&self, _: SessionId, _: AgentId, _: EventId) -> Result<(), NotWritten> {
        self.asked();
        Ok(())
    }

    fn not_stopped(&self, _: NotStopped, still: Still) -> Result<(), NotWritten> {
        self.asked();
        *self.still.lock().expect("what it heard") = Some(still());
        Ok(())
    }

    fn hand(&self, _: Handing) -> Result<Observed, NotWritten> {
        Err(NotWritten::Lost)
    }

    fn ask_shadow(&self) {}

    fn flight(&self) -> Arc<Flight> {
        Arc::default()
    }
}

/// An empty log.
struct Empty(MemoryStore);

impl Log for Empty {
    fn reader(&self) -> io::Result<Box<dyn hive_store::contract::Reader>> {
        Ok(Box::new(self.0.reader()))
    }

    fn watch(&self) -> Watch {
        Growth::new(None).watch()
    }

    fn known(&self) -> Known {
        unreachable!("the part asks for nothing of the installation")
    }
}

/// A part that runs, and a process of a session of which it holds another one by now.
struct Case {
    launched: Launched,
    /// What the part says in the log of the daemon.
    said: crate::daemon::diagnostics::Queue,
    writes: Arc<Writes>,
    intake: Arc<Counts>,
    /// The process for which everything here is begun.
    first: Holding,
    /// The one that stands in its place.
    next: Holding,
    /// What each file of the session's folder held once the next process stood there.
    files: BTreeMap<&'static str, Vec<u8>>,
    home: Home,
}

/// The files that the part and the keeper of a process have in the folder of its session.
const FILES: [&str; 5] = [KEPT, REACH, TREE, LIMITS, ERRORS];

impl Case {
    /// Each process has the harness of this record, as the part knows it.
    fn new(name: &str, harness: Option<Record>) -> Self {
        let home = Home::new(name).expect("a folder");
        let (writes, intake) = (Arc::new(Writes::default()), Arc::new(Counts::default()));
        let mut launched = Launched::new(Given {
            keeper: Keeper::this_program().expect("the program of the test"),
            declaration: hive_claude::adapter::declaration(),
            observing: Arc::new(Nothing),
            intake: Arc::clone(&intake) as Arc<dyn Intake>,
            entropy: Arc::new(hive_core::clock::SeededEntropy::new(1)),
            seams: LaunchSeams::default(),
        });
        let (diagnostics, said) = Diagnostics::new();
        let empty = StoreId::new(hive_core::clock::Draw::given(at(), [9; RANDOM_BYTES]));
        launched
            .start(&With {
                home: home.folder(),
                diagnostics: &diagnostics,
                writer: &(Arc::clone(&writes) as Arc<dyn Write>),
                clock: &(Arc::new(SimulatedClock::new(at())) as Arc<dyn Clock>),
                port: 0,
                log: &Empty(MemoryStore::new(empty)),
                grace: std::time::Duration::from_secs(10),
            })
            .expect("the part starts");
        let folder = home.folder().join(SESSIONS).join("s1");
        fs::create_dir_all(&folder).expect("the folder of the session");
        let reach = serde_json::to_string(&Held {
            session: "s1".into(),
            version: "1.0.0".into(),
            process: folder.to_str().expect("a folder of text").to_owned(),
        });
        let holding = || Holding {
            process: Nth::next(),
            kept: Kept {
                session: SessionId::new(at(), [1; RANDOM_BYTES]),
                run: RunId::new(at(), [2; RANDOM_BYTES]),
                agent: AgentId::new(at(), [3; RANDOM_BYTES]),
                reach: reach.as_ref().expect("a reach").clone(),
            },
            folder: folder.clone(),
            account: None,
            tested: None,
            stopped: false,
            ending: false,
            coming: BTreeSet::new(),
            onward: None,
            harness,
        };
        let (first, next) = (holding(), holding());
        let gone = Record {
            harness: u32::MAX,
            start: Some(7),
            keeper_start: Some(6),
            boot: None,
        };
        let tree = serde_json::to_vec(&harness.unwrap_or(gone)).expect("JSON");
        keep(&folder, &next.kept).expect("what is kept of it");
        fs::write(folder.join(REACH), format!(r#"{{"keeper":{}}}"#, u32::MAX)).expect("a reach");
        fs::write(folder.join(TREE), tree).expect("the record of its tree");
        fs::write(folder.join(LIMITS), "{}").expect("its limits");
        fs::write(folder.join(ERRORS), "").expect("its errors");
        let read = |name| (name, fs::read(folder.join(name)).expect("a file of it"));
        let files = FILES.map(read).into();
        Self {
            launched,
            said,
            writes,
            intake,
            first,
            next,
            files,
            home,
        }
    }

    /// Has the part hold `holding`.
    fn holds(&self, holding: &Holding) {
        let mut running = self.launched.shared.running.lock().expect("the part");
        let held = &mut running.as_mut().expect("it runs").held;
        held.insert(holding.kept.session, holding.clone());
    }

    fn ender(&self, diagnostics: &Diagnostics) -> Ender {
        Ender {
            unstarted: mpsc::channel().0,
            shared: Arc::clone(&self.launched.shared),
            writer: Arc::clone(&self.writes) as Arc<dyn Write>,
            clock: Arc::new(SimulatedClock::new(at())),
            diagnostics: diagnostics.clone(),
            open: Arc::new(AtomicBool::new(true)),
        }
    }

    fn attacher(&self, diagnostics: &Diagnostics) -> Attacher {
        let running = self.launched.shared.running.lock().expect("the part");
        Attacher {
            ender: self.ender(diagnostics),
            shared: Arc::clone(&self.launched.shared),
            control: Arc::clone(&running.as_ref().expect("it runs").control),
            clock: Arc::new(SimulatedClock::new(at())),
            diagnostics: diagnostics.clone(),
            open: Arc::new(AtomicBool::new(true)),
        }
    }

    fn worker(&self, diagnostics: &Diagnostics) -> Worker {
        let ender = self.ender(diagnostics);
        let running = self.launched.shared.running.lock().expect("the part");
        let running = running.as_ref().expect("it runs");
        let empty = StoreId::new(hive_core::clock::Draw::given(at(), [8; RANDOM_BYTES]));
        Worker {
            shared: Arc::clone(&self.launched.shared),
            control: Arc::clone(&running.control),
            spawn: Arc::clone(&running.spawn),
            home: self.home.folder().to_owned(),
            sessions: self.home.folder().join(SESSIONS),
            writer: Arc::clone(&self.writes) as Arc<dyn Write>,
            reader: Mutex::new(Box::new(MemoryStore::new(empty).reader())),
            clock: Arc::clone(&ender.clock),
            diagnostics: diagnostics.clone(),
            open: Arc::clone(&ender.open),
            ender,
            answered: Mutex::default(),
            said_of: Mutex::default(),
        }
    }

    /// The next process stands as it did: it is held, by the same name and as it was, and each file is there.
    fn stands(&self, after: &str) {
        let held = holding(&self.launched.shared, self.next.kept.session);
        let held = held.unwrap_or_else(|| panic!("{after}: it is let go"));
        assert_eq!(held.process, self.next.process, "{after}");
        let is_as_it_was = !held.stopped && held.harness == self.next.harness;
        assert!(is_as_it_was, "{after}: {held:?}");
        for (name, was) in &self.files {
            let now = fs::read(held.folder.join(name)).ok();
            assert_eq!(now.as_ref(), Some(was), "{after}: {name}");
        }
        assert!(!held.has_spent(), "{after}: it counts as spent");
    }
}

/// Each late act, by what it is called in the list: nothing of the next process changes, nothing is written and the daemon
/// says nothing of it.
#[test]
fn nothing_that_comes_late_of_a_process_touches_the_next_one() {
    type Late = fn(&Case, &Diagnostics);
    fn over(gone: bool) -> Over {
        Over {
            ends: true,
            gone,
            said: None,
        }
    }
    let acts: [(&str, Late); 15] = [
        ("the end that a follower told", |case, says| {
            assert_eq!(case.ender(says).end(&case.first, Some(0), at()), Ok(()));
        }),
        ("its loss", |case, says| {
            assert_eq!(case.ender(says).end(&case.first, None, at()), Ok(()));
        }),
        ("what its keeper left", |case, says| {
            case.ender(says).clears_left(&case.first);
        }),
        ("its end at a start of the part", |case, says| {
            let wrote = case.ender(says).end_of_left(&case.first, true);
            assert_eq!(wrote, Ok(false));
        }),
        ("its stop", |case, says| {
            assert_eq!(case.ender(says).settles(&case.first, event()), Ok(()));
        }),
        ("its end by a rotation that was given up", |case, says| {
            let act = Act {
                record: Recorded { event: event() },
                what: What::EndedLate(Box::new(case.first.clone())),
                pending: None,
            };
            let session = act.what.session();
            let tried = (case.worker(says)).stop(session, &act, &mut Queue::default());
            assert!(matches!(tried, Tried::Done));
        }),
        ("the end of its rotation, taken back", |case, says| {
            let took = case.ender(says).takes_back(&case.first, event());
            assert_eq!(took, Ok(false));
        }),
        ("its take-up at a start", |case, says| {
            let asked = case
                .attacher(says)
                .take_up(&case.first, &mut Taking::default());
            assert_eq!(asked, None, "it is asked again");
        }),
        ("its tree at a start", |case, says| {
            case.attacher(says)
                .ends_what_is_left(&case.first, &mut over(false));
        }),
        ("its let go at a start", |case, says| {
            case.attacher(says).forget(&case.first, &mut over(true));
        }),
        ("the record of its harness", |case, _| {
            knows_harness(&case.launched.shared, &case.first);
        }),
        ("its files", |case, _| {
            case.launched.shared.takes_away(&case.first, &FILES);
        }),
        ("its let go", |case, says| {
            case.worker(says).forgets(&case.first);
        }),
        ("a line of its stream", |case, says| {
            let sink = sink_of(case, says);
            sink.take(Observed::default());
            assert_eq!(case.intake.0.load(Ordering::SeqCst), 0, "it is taken");
        }),
        ("its budget", |case, says| sink_of(case, says).spent()),
    ];
    for (what, act) in acts {
        let case = Case::new("launched-late", None);
        case.holds(&case.next);
        let (diagnostics, said) = Diagnostics::new();
        act(&case, &diagnostics);
        case.stands(what);
        assert_eq!(case.writes.asked.load(Ordering::SeqCst), 0, "{what}");
        drop(diagnostics);
        assert_eq!(said.taken(), "", "{what}");
    }
}

/// The sink of a reading of the stream of the first process.
fn sink_of(case: &Case, says: &Diagnostics) -> Arc<SessionSink> {
    SessionSink::new(
        &case.first,
        &case.launched.shared,
        &Arc::new(AtomicBool::new(true)),
        &(Arc::new(SimulatedClock::new(at())) as Arc<dyn Clock>),
        says,
    )
}

/// The next process came while the writer had the end of a stop in hand, or the word that a stop was not carried out. The
/// stop lets go of its own process alone, and the word holds of the next one no more.
#[test]
fn a_stop_that_waited_for_the_writer_touches_the_next_process_as_little() {
    let case = Case::new("launched-late-stop", None);
    for name in [REACH, TREE] {
        fs::remove_file(case.first.folder.join(name)).expect("its keeper takes them away");
    }
    let comes = |case: &Case| {
        let (shared, next) = (Arc::clone(&case.launched.shared), case.next.clone());
        let files = case.files.clone();
        let comes = move || {
            let mut running = shared.running.lock().expect("the part");
            let held = &mut running.as_mut().expect("it runs").held;
            for (name, bytes) in &files {
                fs::write(next.folder.join(name), bytes).expect("a file of the next one");
            }
            held.insert(next.kept.session, next);
        };
        *case.writes.first.lock().expect("what it does first") = Some(Box::new(comes));
    };
    case.holds(&case.first);
    comes(&case);
    let worker = case.worker(&Diagnostics::new().0);
    let session = case.first.kept.session;
    let stop = Act {
        record: Recorded { event: event() },
        what: What::Stop(session),
        pending: None,
    };
    let tried = worker.stop(session, &stop, &mut Queue::default());
    assert!(matches!(tried, Tried::Done), "the stop is done");
    case.stands("a stop");

    // This program stands for the harness, which runs.
    let runs = Record {
        harness: std::process::id(),
        start: start_of(std::process::id()),
        keeper_start: None,
        boot: boot(),
    };
    for (is_replaced, holds) in [(false, true), (true, false)] {
        let case = Case::new("launched-late-told", Some(runs));
        case.holds(&case.first);
        let worker = case.worker(&Diagnostics::new().0);
        if is_replaced {
            comes(&case);
        }
        worker.not_stopped(session, event(), &mut Queue::default());
        let still = *case.writes.still.lock().expect("what it heard");
        assert_eq!(still, Some(holds), "replaced: {is_replaced}");
    }
}

/// Each of these is at work for the last process, and the next one is refused for as long as it is.
#[test]
fn no_process_starts_while_anything_of_the_last_one_is_at_work() {
    type AtWork = fn(&Case) -> Box<dyn std::any::Any>;
    let pending = |case: &Case, pending: &Pending| {
        let folder = case.first.folder.join(PENDING);
        keep_pending(&folder, pending).expect("it is kept")
    };
    let works: [(&str, AtWork); 3] = [
        ("an end that is not written", |case| {
            let mut running = case.launched.shared.running.lock().expect("the part");
            let running = running.as_mut().expect("it runs");
            Box::new(running.unwritten(case.first.kept.session))
        }),
        ("a follower of its stream", |case| Box::new(follows(case))),
        ("the word of an interrupt", |case| {
            // The thread that tells it holds them until the writer did its job.
            let (shared, (held, holds)) = (Arc::clone(&case.launched.shared), mpsc::channel());
            let (lets_go, waits) = mpsc::channel::<()>();
            let thread = std::thread::spawn(move || {
                let _cut = shared.cut();
                held.send(()).expect("the test waits");
                let _ = waits.recv();
            });
            holds.recv().expect("it holds them");
            Box::new(Ends(Some((lets_go, thread))))
        }),
    ];
    let case = Case::new("launched-gate", None);
    let clears = || {
        fs::remove_dir_all(&case.first.folder).expect("its keeper and the part took it away");
        fs::create_dir_all(&case.first.folder).expect("the folder of the session");
    };
    let session = case.first.kept.session;
    let asks = || (case.launched.shared).makes_room(session, &case.first.folder);
    clears();
    for (what, work) in works {
        assert_eq!(asks(), Ok(()), "before {what}");
        let at_work = work(&case);
        assert_eq!(asks(), Err(NOT_FINISHED), "{what}");
        drop(at_work);
        assert_eq!(asks(), Ok(()), "behind {what}");
    }
    // A keeper that took its start, which is this process, is waited for, and a launch that failed holds its session then.
    let holds = || (case.worker(&Diagnostics::new().0)).may_be_left(session, &case.first.folder);
    let way = claim::takes(&case.first.folder, event()).expect("nobody took it");
    assert_eq!((asks(), holds()), (Err(COMES), true), "a keeper on its way");
    way.over();
    assert_eq!((asks(), holds()), (Ok(()), false), "behind its way");
    let recorded = EventId::new(at(), [6; RANDOM_BYTES]);
    let prompt = Pending::Prompt {
        event: recorded,
        text: "Weigh the pears.".into(),
        prompt: ExternalId::from_reported("p1").expect("an id"),
        person: true,
    };
    for waits in [&prompt, &Pending::Stop { event: event() }] {
        let file = pending(&case, waits);
        assert_eq!(asks(), Err(NOT_FINISHED), "{waits:?}");
        fs::remove_file(file).expect("it is done");
        assert_eq!(asks(), Ok(()), "behind {waits:?}");
    }
    // The hub takes back the end of a rotation that was given up, as that of the last process. Once it was told, nothing of it
    // stays: it would name an end of the next process in the folder as its own.
    let given_up = |told| Pending::GivenUp {
        event: event(),
        at: at(),
        told,
    };
    let file = pending(&case, &given_up(false));
    assert_eq!(asks(), Err(NOT_FINISHED), "given up, and nobody was told");
    fs::remove_file(file).expect("it is done");
    let file = pending(&case, &given_up(true));
    assert_eq!(asks(), Ok(()), "given up, and the hub was told");
    assert!(absent(&file), "it says nothing of the next process");
    // None of these is ever done: one that no build reads, and a stop that was taken back, whose prompt is over.
    let unread = case.first.folder.join(PENDING).join("1-unread.json");
    fs::write(unread, "{").expect("a file that does not read");
    for by in [None, Some(recorded)] {
        pending(&case, &Pending::TakenBack { event: event(), by });
    }
    assert_eq!(asks(), Ok(()), "what does not read, and a stop taken back");
    // Beside its prompt it may be a stop again, until that prompt is over.
    let file = pending(&case, &prompt);
    assert_eq!(asks(), Err(NOT_FINISHED), "a stop beside its prompt");
    fs::remove_file(file).expect("it is over");
    assert_eq!(asks(), Ok(()), "behind that prompt");

    // The part holds a process that ended by itself, and the last lines of its stream are on their way.
    for (what, was_given, is_short, room) in [
        ("nobody read it", None, false, Err(NOT_FINISHED)),
        (
            "its follower gave up",
            Some(Gave::Broken),
            false,
            Err(NOT_FINISHED),
        ),
        (
            "a line of it was not kept",
            Some(Gave::Whole),
            true,
            Err(NOT_FINISHED),
        ),
        ("each line was taken", Some(Gave::Whole), false, Ok(())),
    ] {
        case.holds(&case.first);
        fs::write(case.first.folder.join(ERRORS), "").expect("its errors");
        if let Some(was_given) = was_given {
            let running = case.launched.shared.running.lock().expect("the part");
            let process = case.first.folder.to_str().expect("a folder of text");
            let spawn = &running.as_ref().expect("it runs").spawn;
            spawn.gave(process, 0, was_given);
        }
        let mut short = case.launched.shared.short.lock().expect("the sessions");
        if is_short {
            short.insert(session);
        } else {
            short.remove(&session);
        }
        drop(short);
        assert_eq!(asks(), room, "{what}");
    }

    // What an earlier daemon left of the interrupts of that process is told of no other one.
    let left = vec![(event(), case.first.folder.join("left"))];
    case.launched.shared.cut().insert(session, left);
    assert_eq!(asks(), Ok(()));
    assert!(case.launched.shared.cut().is_empty(), "it would be told");
}

/// The words on a process that is still starting name the longest wait for it.
#[test]
fn the_words_on_a_start_under_way_name_the_longest_wait() {
    assert_eq!(claim::COMES_MOST + AGAIN_LONGEST, 2 * 60_000);
    assert!(COMES.ends_with("Ask again in two minutes."), "{COMES}");
}

/// The part follows the stream of the first process, whose keeper is this thread of the test: the keeper took its reach away
/// already, and the follower is left until the keeper tells it that the stream is over, as this is dropped.
fn follows(case: &Case) -> Followed {
    /// Lines that say that their follower is over as they are dropped, behind all else that it has.
    struct Quiet(#[allow(dead_code, reason = "its end is what is heard of it")] Sender<()>);
    impl Lines for Quiet {
        fn line(&self, _: u64, _: &[u8]) {}
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let reach = Reach {
        port: listener.local_addr().expect("its address").port(),
        token: "ab".repeat(32),
        proof: ProofKey::from_bytes([0x17; 32]),
        keeper: std::process::id(),
        since: at(),
    };
    let file = case.first.folder.join(REACH);
    fs::write(&file, serde_json::to_vec(&reach).expect("JSON")).expect("its reach");
    let keeps = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the follower");
        let mut asks = BufReader::new(stream);
        let mut nonce = String::new();
        asks.read_line(&mut nonce).expect("a line of the follower");
        let nonce = Nonce::read(nonce.trim_end()).expect("a nonce");
        let tell = Tell::Proof {
            proof: reach.proof.prove(&nonce),
        };
        write_tell(asks.get_mut(), &tell, &[]).expect("it is told");
        for _ in ["the token", "the ask"] {
            asks.read_line(&mut String::new()).expect("a line of it");
        }
        asks.into_inner()
    });
    let (told, is_over) = mpsc::channel();
    let running = case.launched.shared.running.lock().expect("the part");
    let process = case.first.folder.to_str().expect("a folder of text");
    let spawn = &running.as_ref().expect("it runs").spawn;
    (spawn.attach(process, 0, Arc::new(Quiet(told)))).expect("it follows");
    fs::remove_file(file).expect("the keeper took it away");
    Followed {
        keeper: keeps.join().expect("the keeper"),
        is_over,
    }
}

/// A follower that is left ([`follows`]).
struct Followed {
    keeper: TcpStream,
    is_over: Receiver<()>,
}

impl Drop for Followed {
    fn drop(&mut self) {
        let over = Tell::Ended { code: Some(0) };
        write_tell(&mut self.keeper, &over, &[]).expect("it is told");
        let _ = self.is_over.recv();
    }
}

/// The thread of a test that ends, and is waited for, as this is dropped.
struct Ends(Option<(Sender<()>, JoinHandle<()>)>);

impl Drop for Ends {
    fn drop(&mut self) {
        if let Some((lets_go, thread)) = self.0.take() {
            drop(lets_go);
            thread.join().expect("the thread of the test");
        }
    }
}

/// What the system does not give of the last process may be a stop or a prompt that is to be done still, so it keeps the
/// next one off the session, for as long as it is there. The person hears that and no promise of a minute, and the log of the
/// daemon names the file, once. What waits beside it is over in a moment, and is said alone.
#[test]
fn a_file_that_does_not_read_is_named_to_the_person() {
    type Makes<'a> = &'a dyn Fn(&Path);
    let case = Case::new("launched-unread", None);
    let (session, folder) = (case.first.kept.session, &case.first.folder);
    let asks = || (case.launched.shared).makes_room(session, folder);
    let clears = || {
        fs::remove_dir_all(folder).expect("its keeper and the part took it away");
        fs::create_dir_all(folder).expect("the folder of the session");
    };
    let a_folder = |path: &Path| fs::create_dir_all(path).expect("a folder in the place of a file");
    let a_file = |path: &Path| fs::write(path, "{").expect("a file that does not read");
    let start = folder.join("starts").join("1.keeper");
    let unread: [(PathBuf, Makes<'_>); 5] = [
        (folder.join(PENDING).join("1-refused.json"), &a_folder),
        (folder.join(PENDING), &a_file),
        (folder.join(KEPT), &a_folder),
        (folder.join(KEPT), &a_file),
        (start, &a_folder),
    ];
    for (path, makes) in &unread {
        clears();
        assert_eq!(asks(), Ok(()), "before {}", path.display());
        makes(path);
        case.said.taken();
        for _ in 0..3 {
            assert_eq!(asks(), Err(UNREAD), "{}", path.display());
        }
        let said = case.said.taken();
        assert_eq!(said.lines().count(), 1, "{said}");
        let names = [path.display().to_string(), session.to_string()];
        assert!(names.iter().all(|name| said.contains(name)), "{said}");
        clears();
        assert_eq!(asks(), Ok(()), "behind {}", path.display());
    }
    clears();
    a_folder(&unread[0].0);
    let stop = Pending::Stop { event: event() };
    let stop = keep_pending(&folder.join(PENDING), &stop).expect("it is kept");
    assert_eq!(asks(), Err(NOT_FINISHED), "a stop is under way");
    fs::remove_file(stop).expect("it is done");
    assert_eq!(asks(), Err(UNREAD), "the other file is there still");
}
