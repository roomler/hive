//! A transcript whose folder gives no answer for a while, by the ticks of the importer and the passes of the drain, over a disk
//! that the test plays. Why a tick takes longer than it should: each does its work besides its wait, and those of a first import
//! read thousands of files.

use hive_core::id::NodeId;

use super::*;
use crate::daemon::picture::Reported;

/// The time from one pass of the drain to the next, in milliseconds (`listen.rs`).
const PASS: u64 = 10_000;

/// The folder of the transcript.
const SHOP: &str = "/work/shop";

/// The folder of a worker of its session.
const TILL: &str = "/srv/till";

/// A daemon with one transcript.
struct Daemon {
    _home: Home,
    hub: Arc<Mutex<Hub<MemoryStore>>>,
    kept: Keeper,
    importer: Importer,
    case: Case,
    clock: Arc<SimulatedClock>,
    /// How many milliseconds are left to the next pass of the drain.
    next: u64,
}

impl Daemon {
    fn new(name: &str) -> Self {
        let (home, _) = listed(name, &recorded_in(SHOP));
        Self::of(home, true)
    }

    /// One with the transcripts of a session and of its worker, as they were recorded, each in its own folder.
    fn with_a_worker(name: &str, by_the_picture: bool) -> Self {
        let of = |name: &str| recording(&format!("release-2.1.347/{name}"));
        let (home, path) = listed(name, &all_in(SHOP, &of("i1-sitting")));
        let below = path.with_extension("").join("subagents");
        std::fs::create_dir_all(&below).expect("the folder is made");
        let worker = all_in(TILL, &of("i1-sitting-worker"));
        std::fs::write(below.join("agent-a0a0000aaa0000c3d.jsonl"), worker).expect("it is written");
        Self::of(home, by_the_picture)
    }

    fn of(home: Home, by_the_picture: bool) -> Self {
        let clock = Arc::new(SimulatedClock::new(minute(0)));
        let (hub, writer) = hub_at(&clock);
        let case = Case::with([SHOP, TILL]);
        if by_the_picture {
            let (waits, _) = Waits::open(home.folder(), BOUNDS);
            lock(&hub).go_by(&case.picture, waits);
        }
        lock(&hub).resolve_on(Arc::clone(&case.disk) as _);
        lock(&hub).declare(Arc::new(Lists));
        let mut kept = keeper(&hub, &writer);
        kept.clock = Arc::clone(&clock) as _;
        let importer = Importer::claude_code(home.folder(), &mut kept).expect("it starts");
        Self {
            _home: home,
            hub,
            kept,
            importer,
            case,
            clock,
            next: PASS,
        }
    }

    /// Has the time go on for both clocks, with each pass of the drain that comes in it. What a pass asks for is read before the
    /// next one, but for what hangs.
    fn passes_by(&mut self, mut millis: u64, hangs: bool) {
        while millis > 0 {
            let step = millis.min(self.next);
            let by = hive_core::time::Duration::from_millis(step).expect("a time");
            self.clock.advance(by);
            self.case.own_clock().advance(by);
            millis -= step;
            self.next -= step;
            if self.next == 0 {
                self.next = PASS;
                if let Some(leaving) = lock(&self.hub).leaving() {
                    leaving.asks_again();
                }
                self.rests(hangs);
            }
        }
    }

    fn rests(&self, hangs: bool) {
        if !hangs {
            self.case.is_at_rest();
        }
    }

    /// Whether a tick reads the transcript, `millis` after the last one.
    fn reads(&mut self, millis: u64, hangs: bool) -> bool {
        self.passes_by(millis, hangs);
        let is_read = tick(&mut self.importer, &mut self.kept).parts > 0;
        assert_eq!(is_read, !logged(&self.hub).is_empty());
        self.rests(hangs);
        is_read
    }
}

/// The project of each folder of the test.
struct Lists;

impl Declarations for Lists {
    fn declared(&self, _node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        let at = [SHOP, TILL].iter().position(|one| folder.text() == *one)?;
        let project = format!("019af463-8f9b-7001-8203-04050607080{at}");
        Some(project.parse().expect("an id"))
    }
}

/// A session and its worker work in two folders, and each transcript names its own. The run is the one of the session: it has the
/// project of its folder and begins as it did, and the log holds no other word of it, also where the folder of the worker is known
/// first. So it is where a hub asks the disk itself.
#[test]
fn a_session_with_a_worker_is_filed_by_its_own_folder() {
    let run_of = |away: Option<u64>| {
        let mut daemon = Daemon::with_a_worker("import-left-worker", away.is_some());
        let till = Folder::new(TILL).expect("a folder");
        let till = Reported::in_a_transcript(till, daemon.kept.beside.clone());
        let _ = daemon.case.picture.reported(&till);
        daemon.case.is_at_rest();
        daemon
            .case
            .disk
            .turns(SHOP, (away > Some(0)).then_some(Does::Hangs));
        for at in 0..2 * importer::HEAD_TICKS {
            if away == Some(at) {
                daemon.case.disk.turns(SHOP, None);
                daemon.case.is_at_rest();
            }
            tick(&mut daemon.importer, &mut daemon.kept);
            let hangs = away.is_some_and(|away| at < away);
            daemon.rests(hangs);
            daemon.passes_by(5_020, hangs);
        }
        let events = logged(&daemon.hub);
        let of = |kind: &str| -> Vec<(Value, Value)> {
            let of_kind = events.iter().filter(|event| event["kind"] == kind);
            of_kind
                .map(|event| (event["at"].clone(), event["data"]["project"].clone()))
                .collect()
        };
        (of("run.started"), of("session.met"), events.len())
    };
    let itself = run_of(None);
    let own = "019af463-8f9b-7001-8203-040506070800";
    let runs = &itself.0;
    assert_eq!((runs.len(), &runs[0].1), (1, &json!(own)), "the premise");
    for away in [0, 3] {
        assert_eq!(run_of(Some(away)), itself, "away for {away} ticks");
    }
}

/// The writer of a store that keeps nothing while `is_full` says so.
struct Full {
    through: Arc<dyn Write>,
    is_full: Arc<AtomicBool>,
}

impl Write for Full {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        if self.is_full.load(Ordering::SeqCst) {
            return Err(NotWritten::Store(StoreError::new("the disk is full")));
        }
        self.through.hand(handing)
    }

    fn leaves(&self, lines: &[u8]) -> bool {
        self.through.leaves(lines)
    }

    fn ask_shadow(&self) {
        self.through.ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.through.flight()
    }

    fn looked(&self, look: Look) {
        self.through.looked(look);
    }
}

/// Eight sessions are left for their folder, each with a worker in another one, and their transcripts rest. Then the store keeps
/// nothing for longer than the daemon remembers a file that is gone, so each tick ends at the transcript of one more session. Once
/// the store and then the folder are back, each session still has the project of its own folder and not that of its worker.
#[test]
fn a_store_that_is_full_for_minutes_files_no_session_by_its_worker() {
    let of = |name: &str| recording(&format!("release-2.1.347/{name}"));
    let own = String::from_utf8(all_in(SHOP, &of("i1-sitting"))).expect("a text");
    let worker = String::from_utf8(all_in(TILL, &of("i1-sitting-worker"))).expect("a text");
    let (home, path) = listed("import-left-full", own.as_bytes());
    let recorded = session_of(own.as_bytes());
    let writes = |session: &str, own: &str| {
        let path = path.with_file_name(format!("{session}.jsonl"));
        std::fs::write(path, own.replace(&recorded, session)).expect("it is written");
    };
    let named = |n: usize| format!("{}{n:02x}", &recorded[..recorded.len() - 2]);
    std::fs::remove_file(&path).expect("it is named anew");
    for n in 1..=8 {
        let session = named(n);
        writes(&session, &own);
        let below = path.with_file_name(&session).join("subagents");
        std::fs::create_dir_all(&below).expect("the folder is made");
        let worker = worker.replace(&recorded, &session);
        std::fs::write(below.join("agent-a0a0000aaa0000c3d.jsonl"), worker).expect("it is written");
    }
    let mut daemon = Daemon::of(home, true);
    let is_full = Arc::new(AtomicBool::new(false));
    daemon.kept.writer = Arc::new(Full {
        through: Arc::clone(&daemon.kept.writer),
        is_full: Arc::clone(&is_full),
    });
    daemon.case.disk.turns(SHOP, Some(Does::Hangs));
    let ticks = |daemon: &mut Daemon, ticks: u64, hangs: bool| {
        for _ in 0..ticks {
            let ticked = tick(&mut daemon.importer, &mut daemon.kept);
            assert_eq!(
                daemon.kept.refused,
                is_full.load(Ordering::SeqCst),
                "{ticked:?}"
            );
            daemon.case.is_back(TILL);
            daemon.passes_by(5_020, hangs);
        }
    };
    ticks(&mut daemon, importer::HEAD_TICKS, true);
    assert_eq!(logged(&daemon.hub).len(), 0, "each of them waits");
    // It comes before the others in the walk, so a tick that ends there looks at none of them.
    writes(&named(0), &own.replace(SHOP, TILL));
    is_full.store(true, Ordering::SeqCst);
    ticks(&mut daemon, 8 * importer::HEAD_TICKS, true);
    is_full.store(false, Ordering::SeqCst);
    ticks(&mut daemon, 2 * importer::HEAD_TICKS, true);
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
    ticks(&mut daemon, 3 * importer::HEAD_TICKS, false);
    let runs = logged(&daemon.hub).into_iter();
    let runs = runs.filter(|event| event["kind"] == "run.started");
    let projects: Vec<Value> = runs.map(|event| event["data"]["project"].clone()).collect();
    let of = |at: u8| json!(format!("019af463-8f9b-7001-8203-04050607080{at}"));
    let count = |project: &Value| projects.iter().filter(|one| *one == project).count();
    assert_eq!((count(&of(0)), count(&of(1))), (8, 1), "{projects:?}");
}

/// The daemon stops while a transcript is left. The tick ends at the next part of lines, as it does at any other one.
#[test]
fn a_tick_over_what_was_left_ends_as_the_daemon_stops() {
    let mut daemon = Daemon::new("import-left-stops");
    daemon.case.disk.turns(SHOP, Some(Does::Hangs));
    for stops in [false, true] {
        daemon.kept.stopping.store(stops, Ordering::SeqCst);
        assert!(!daemon.reads(0, true));
        assert_eq!(daemon.kept.refused, stops);
    }
}

/// How many ticks it takes to read the transcript, each `millis` after the last one, once its folder gave no answer for `away` of
/// them.
fn read_after(away: u64, millis: u64) -> Option<u64> {
    let mut daemon = Daemon::new(&format!("import-left-{away}-{millis}"));
    daemon.case.disk.turns(SHOP, Some(Does::Hangs));
    for tick in 0..away {
        assert!(!daemon.reads(millis, true), "tick {tick} of {away}");
    }
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
    (1..=2 * importer::HEAD_TICKS).find(|_| daemon.reads(millis, false))
}

/// A transcript that was left often rests, and is asked for once in so many ticks. However long a tick takes, and at whichever of
/// them the folder is back, the next time that it is asked for its folder is known.
#[test]
fn a_transcript_that_rests_is_read_once_its_folder_is_back() {
    let rests = importer::HEAD_TICKS;
    for millis in [5_000, 5_020, 7_500, 65_000] {
        for away in rests - 1..=2 * rests + 1 {
            let read = read_after(away, millis);
            assert!(
                read.is_some_and(|ticks| ticks <= rests + 1),
                "{away} ticks of {millis} ms: {read:?}"
            );
        }
    }
}

/// The disk answers, so no more than the first tick leaves the transcript.
#[test]
fn a_transcript_whose_folder_answers_is_left_for_one_tick() {
    for millis in [5_000, 5_020, 7_500, 65_000, 600_000] {
        assert_eq!(read_after(0, millis), Some(2), "ticks of {millis} ms");
    }
}
