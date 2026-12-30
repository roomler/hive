//! A transcript whose folder gives no answer for a while, by the ticks of the importer and the passes of the drain, over a disk
//! that the test plays. Why a tick takes longer than it should: each does its work besides its wait, and those of a first import
//! read thousands of files.

use hive_core::id::NodeId;
use hive_core::time::Timestamp;

use super::*;
use crate::daemon::picture::{NotRead, Reported, Unread};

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
    /// The writer of the hub, which its keeper has in the hand of the test ([`Handled`]).
    writer: Arc<dyn Write>,
    kept: Keeper,
    importer: Importer,
    path: PathBuf,
    case: Case,
    clock: Arc<SimulatedClock>,
    /// How many milliseconds are left to the next pass of the drain.
    next: u64,
}

impl Daemon {
    fn new(name: &str) -> Self {
        Self::of(listed(name, &recorded_in(SHOP)), true)
    }

    /// Has the session of the transcript begin at `at`.
    fn begins_at(&self, at: Timestamp) {
        let own = std::fs::read_to_string(&self.path).expect("the transcript");
        let lines = own.lines().map(|line| {
            let mut line: Value = serde_json::from_str(line).expect("a line is JSON");
            if let Some(time) = line.get_mut("timestamp") {
                *time = json!(at.to_string());
            }
            format!("{line}\n")
        });
        std::fs::write(&self.path, lines.collect::<String>()).expect("it is written");
    }

    /// Writes the transcript of one more session in `folder`, whose id ends with `n`. It comes before the first one in the walk.
    fn writes_another(&self, n: u8, folder: &str) {
        let own = recorded_in(folder);
        let recorded = session_of(&own);
        let session = format!("{}{n:02x}", &recorded[..recorded.len() - 2]);
        let own = String::from_utf8(own).expect("a text");
        let path = self.path.with_file_name(format!("{session}.jsonl"));
        std::fs::write(path, own.replace(&recorded, &session)).expect("it is written");
    }

    /// One with the transcripts of a session and of its worker, as they were recorded, each in its own folder.
    fn with_a_worker(name: &str, by_the_picture: bool) -> Self {
        let of = |name: &str| recording(&format!("release-2.1.347/{name}"));
        let (home, path) = listed(name, &all_in(SHOP, &of("i1-sitting")));
        let below = path.with_extension("").join("subagents");
        std::fs::create_dir_all(&below).expect("the folder is made");
        let worker = all_in(TILL, &of("i1-sitting-worker"));
        std::fs::write(below.join("agent-a0a0000aaa0000c3d.jsonl"), worker).expect("it is written");
        Self::of((home, path), by_the_picture)
    }

    fn of((home, path): (Home, PathBuf), by_the_picture: bool) -> Self {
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
        kept.writer = Arc::new(Handled::over(Arc::clone(&writer)));
        let importer = Importer::claude_code(home.folder(), &mut kept).expect("it starts");
        Self {
            _home: home,
            hub,
            writer,
            kept,
            importer,
            path,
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

    fn takes_soon(&self, within: Duration) -> bool {
        self.through.takes_soon(within)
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
    let mut daemon = Daemon::of((home, path.clone()), true);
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

/// How many looks follow one another at once until nothing calls for one more, and how many of them took a part. The first is a
/// tick.
fn ticks_at_once(daemon: &mut Daemon) -> (usize, usize) {
    let (mut ticks, mut took, mut is_again) = (0, 0, false);
    loop {
        let looks = if is_again { look_again } else { tick };
        let ticked = looks(&mut daemon.importer, &mut daemon.kept);
        ticks += 1;
        took += usize::from(ticked.parts > 0);
        is_again = ticks_again(&ticked, &daemon.kept, is_again);
        assert!(ticks < 100, "they never end: {ticked:?}");
        if !is_again {
            return (ticks, took);
        }
    }
}

/// Nobody asked for the folder of a new transcript before, so the tick that finds it leaves it. The disk answers at once, and the
/// next tick follows then and not after the time between two ticks: no clock goes on here. A tick that leaves nothing, and one whose
/// folder is known to give no answer, are followed by none. It is so for each session that comes later too, in a new folder and in
/// one that was read before the session began.
#[test]
fn a_new_transcript_is_read_at_once_where_its_folder_answers() {
    let mut daemon = Daemon::new("import-left-at-once");
    assert_eq!(ticks_at_once(&mut daemon), (2, 1));
    assert!(!logged(&daemon.hub).is_empty());
    assert_eq!(ticks_at_once(&mut daemon), (1, 0), "nothing is left");
    daemon.writes_another(0, TILL);
    assert_eq!(ticks_at_once(&mut daemon), (2, 1), "one that came later");

    let mut daemon = Daemon::new("import-left-known-before");
    let shop = Folder::new(SHOP).expect("a folder");
    let shop = Reported::in_a_transcript(shop, daemon.kept.beside.clone());
    let _ = daemon.case.picture.reported(&shop);
    daemon.case.is_at_rest();
    daemon.passes_by(5_000, false);
    daemon.begins_at(daemon.case.own_clock().now());
    daemon.passes_by(5, false);
    assert_eq!(ticks_at_once(&mut daemon), (2, 1), "it was read before");

    let mut daemon = Daemon::new("import-left-hangs-at-once");
    daemon.case.disk.turns(SHOP, Some(Does::Hangs));
    assert_eq!(ticks_at_once(&mut daemon), (1, 0), "the folder hangs");
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
}

/// One folder hangs and another answers. The tick that follows at once reads what lies in the other, and none follows that for the
/// one that hangs. It is read by the first tick after its folder is back.
#[test]
fn a_folder_that_hangs_holds_up_no_other_and_calls_for_no_tick() {
    let mut daemon = Daemon::new("import-left-one-hangs");
    daemon.writes_another(0, TILL);
    daemon.case.disk.turns(SHOP, Some(Does::Hangs));
    assert_eq!(ticks_at_once(&mut daemon), (2, 1));
    assert_eq!(ticks_at_once(&mut daemon), (1, 0), "it hangs still");
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
    let (_, took) = ticks_at_once(&mut daemon);
    assert_eq!(took, 1, "its folder is back");
}

/// The disk is slow, so the time of the wait is over before it answers. No tick follows, then or once the clock says that the
/// folder is late, and the transcript is read by the first tick after the answer.
#[test]
fn a_slow_disk_is_waited_for_within_the_time_alone() {
    let mut daemon = Daemon::new("import-left-slow");
    daemon.kept.writer = Arc::new(Handled {
        within: Some(Duration::ZERO),
        ..Handled::over(Arc::clone(&daemon.writer))
    });
    daemon.case.disk.turns(SHOP, Some(Does::Dawdles));
    assert_eq!(ticks_at_once(&mut daemon), (1, 0));
    for _ in 0..3 {
        daemon.passes_by(5_000, true);
        assert_eq!(ticks_at_once(&mut daemon), (1, 0), "it is late");
    }
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
    let (_, took) = ticks_at_once(&mut daemon);
    assert_eq!(took, 1, "its folder answered");
}

/// A session and its worker, each in a folder of its own, are both read by the one tick that follows.
#[test]
fn a_session_and_its_worker_are_read_at_once() {
    let mut daemon = Daemon::with_a_worker("import-left-both-at-once", true);
    assert_eq!(ticks_at_once(&mut daemon), (2, 1));
    let left = tick(&mut daemon.importer, &mut daemon.kept).left;
    assert!(left.is_empty(), "{left:?}");
}

/// The writer of a daemon in which a test has a hand, and whose stop comes as the first tick ends.
struct Handled {
    through: Arc<dyn Write>,
    stop: Mutex<Option<oneshot::Sender<()>>>,
    /// What it says of all that is left, in the place of the hub.
    soon: Option<bool>,
    /// What happens as the importer begins to wait for the disk, and not before.
    answers: Box<dyn Fn() + Send + Sync>,
    /// How long it waits for the disk, in the place of what the importer says: as long as the disk of a test takes, so that no
    /// test goes by how busy the machine is.
    within: Option<Duration>,
    /// How long the importer said that it waits, each time.
    said: Arc<Mutex<Vec<Duration>>>,
}

impl Handled {
    /// One that does as `through` does, and whose stop never comes.
    fn over(through: Arc<dyn Write>) -> Self {
        Self {
            through,
            stop: Mutex::default(),
            soon: None,
            answers: Box::new(|| ()),
            within: Some(WAIT),
            said: Arc::default(),
        }
    }
}

impl Write for Handled {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.through.hand(handing)
    }

    fn leaves(&self, lines: &[u8]) -> bool {
        self.through.leaves(lines)
    }

    fn takes_soon(&self, within: Duration) -> bool {
        self.said.lock().expect("what it said").push(within);
        (self.answers)();
        let soon = self.soon;
        let within = self.within.unwrap_or(within);
        soon.unwrap_or_else(|| self.through.takes_soon(within))
    }

    fn ask_shadow(&self) {
        self.through.ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.through.flight()
    }

    fn looked(&self, look: Look) {
        self.through.looked(look);
        let stop = self
            .stop
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let _ = stop.map(|stop| stop.send(()));
    }
}

/// The disk answers only once the importer waits for it. After a tick the thread of the importer waits for its timer or the
/// stop, and the stop is there already. So what it read, it read before it waited for either.
#[test]
fn the_thread_of_the_importer_reads_a_new_transcript_before_its_timer() {
    let Daemon {
        _home,
        hub,
        writer,
        mut kept,
        importer,
        case,
        ..
    } = Daemon::new("import-left-thread");
    case.disk.turns(SHOP, Some(Does::Dawdles));
    let disk = Arc::clone(&case.disk);
    let (stop, stopped) = oneshot::channel();
    kept.writer = Arc::new(Handled {
        stop: Mutex::new(Some(stop)),
        answers: Box::new(move || disk.turns(SHOP, None)),
        ..Handled::over(writer)
    });
    run(importer, &mut kept, &|_| (), &stays(), stopped);
    assert!(!logged(&hub).is_empty());
}

/// A tick that followed at once and took nothing is followed by none, whatever the hub says of what is left. So no tick follows
/// another without end.
#[test]
fn a_tick_at_once_that_took_nothing_is_the_last() {
    let mut daemon = Daemon::new("import-left-last");
    daemon.kept.writer = Arc::new(Handled {
        soon: Some(true),
        ..Handled::over(Arc::clone(&daemon.writer))
    });
    let of = |parts: u64| importer::Ticked {
        parts,
        left: ["one".to_owned()].into(),
        ..importer::Ticked::default()
    };
    let again = |parts, is_again| ticks_again(&of(parts), &daemon.kept, is_again);
    assert!(again(0, false) && again(1, true));
    assert!(!again(0, true));
}

/// The daemon stops before the importer waits for the disk, or meanwhile. It does not begin to wait, and it looks no more.
#[test]
fn no_look_follows_at_once_as_the_daemon_stops() {
    for stops_before in [true, false] {
        let mut daemon = Daemon::new("import-left-stops-at-once");
        let stopping = Arc::clone(&daemon.kept.stopping);
        let said = Arc::default();
        daemon.kept.writer = Arc::new(Handled {
            answers: Box::new(move || stopping.store(true, Ordering::SeqCst)),
            said: Arc::clone(&said),
            ..Handled::over(Arc::clone(&daemon.writer))
        });
        let ticked = tick(&mut daemon.importer, &mut daemon.kept);
        assert_eq!(ticked.left.len(), 1, "the premise");
        daemon.kept.stopping.store(stops_before, Ordering::SeqCst);
        assert!(!ticks_again(&ticked, &daemon.kept, false));
        let waits = said.lock().expect("what it said").len();
        assert_eq!(waits, usize::from(!stops_before));
        assert!(daemon.writer.takes_soon(WAIT), "its folder answers");
    }
}

/// The store keeps nothing, so the tick ends at a part that it refused. The next one tries again after the usual pause, though the
/// folder of what was left before that part answers now.
#[test]
fn no_look_follows_at_once_where_the_store_keeps_nothing() {
    let mut daemon = Daemon::new("import-left-full-at-once");
    daemon.writes_another(0, TILL);
    for folder in [SHOP, TILL] {
        daemon.case.disk.turns(folder, Some(Does::Dawdles));
    }
    tick(&mut daemon.importer, &mut daemon.kept);
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_back(SHOP);
    let disk = Arc::clone(&daemon.case.disk);
    daemon.kept.writer = Arc::new(Handled {
        answers: Box::new(move || disk.turns(TILL, None)),
        ..Handled::over(Arc::new(Full {
            through: Arc::clone(&daemon.writer),
            is_full: Arc::new(AtomicBool::new(true)),
        }))
    });
    assert_eq!(ticks_at_once(&mut daemon), (1, 0));
    assert!(daemon.kept.refused, "the premise");
    daemon.case.disk.turns(TILL, None);
    assert!(daemon.writer.takes_soon(WAIT), "it would be taken");
}

/// A transcript rests, as its folder gave no answer for more than a minute. The folder is back, and the ticks that do not come to
/// the transcript are followed by no look that would not come to it either.
#[test]
fn a_transcript_that_rests_calls_for_no_look() {
    let mut daemon = Daemon::new("import-left-rests");
    daemon.case.disk.turns(SHOP, Some(Does::Hangs));
    let next = |daemon: &mut Daemon, hangs: bool| {
        daemon.passes_by(5_020, hangs);
        ticks_at_once(daemon)
    };
    for _ in 0..=importer::HEAD_TICKS {
        assert_eq!(next(&mut daemon, true), (1, 0));
    }
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
    let looks: Vec<_> = (0..importer::HEAD_TICKS)
        .map(|_| next(&mut daemon, false))
        .collect();
    let read = looks.iter().position(|(_, took)| *took == 1);
    assert!(read > Some(0), "the premise: {looks:?}");
    assert!(looks.iter().all(|(looks, _)| *looks == 1), "{looks:?}");
}

/// The writer of a daemon whose disk answers for one more session each time that the importer waits for it.
struct OneByOne {
    through: Arc<dyn Write>,
    /// The sessions of which it takes something.
    takes: Mutex<Vec<String>>,
    /// Those of which it does not yet.
    left: Mutex<Vec<String>>,
}

impl Write for OneByOne {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        let takes = self.takes.lock().expect("what it takes");
        if handing.bytes.is_empty() || takes.contains(&session_of(&handing.bytes)) {
            return self.through.hand(handing);
        }
        let not = NotRead {
            at: SHOP.into(),
            why: None,
        };
        Err(NotWritten::Store(StoreError::new(not)))
    }

    fn takes_soon(&self, _: Duration) -> bool {
        let next = self.left.lock().expect("what is left").pop();
        let mut takes = self.takes.lock().expect("what it takes");
        let before = takes.len();
        takes.extend(next);
        takes.len() > before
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

/// The disk is slow at the first start, and many folders answer one after the other. Every transcript is read by a look that follows
/// at once, also after more looks than the ticks after which one that is left rests.
#[test]
fn a_first_start_over_a_slow_disk_goes_on_at_once_to_its_end() {
    let (hub, writer) = hub();
    let mut daemon = Daemon::new("import-left-many");
    (0..40).for_each(|n| daemon.writes_another(n, SHOP));
    let names = daemon.path.parent().expect("a folder").read_dir();
    let names = names.expect("the transcripts").map(|entry| {
        let path = entry.expect("a transcript").path();
        path.file_stem()
            .expect("a name")
            .to_str()
            .expect("a text")
            .to_owned()
    });
    let names: Vec<String> = names.collect();
    let many = names.len();
    assert!(many as u64 > 3 * importer::HEAD_TICKS, "the premise");
    daemon.hub = hub;
    daemon.kept.writer = Arc::new(OneByOne {
        through: writer,
        takes: Mutex::default(),
        left: Mutex::new(names),
    });
    assert_eq!(ticks_at_once(&mut daemon), (many + 1, many));
    assert_eq!(daemon.kept.ticks, 1, "one tick, and looks behind it");
}

/// The checkouts of a daemon, none, whose clock goes on as they are asked for the first time after `by` was set.
struct Moves {
    clock: SimulatedClock,
    by: Arc<Mutex<Option<hive_core::time::Duration>>>,
}

impl Checkouts for Moves {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn is_known(&self, _: &Reported, _: Option<Timestamp>) -> Result<(), Unread> {
        let by = self.by.lock().expect("a time").take();
        by.map_or(Ok(()), |by| {
            self.clock.advance(by);
            Ok(())
        })
    }
}

/// The importer waits for half a second and no longer. One folder answers and another does not, and the clock of the daemon goes on by
/// half a second as it waits for that one: then the wait is over, and what lies in the first is read.
#[test]
fn the_importer_waits_for_half_a_second_at_most() {
    let mut daemon = Daemon::new("import-left-half-a-second");
    daemon.writes_another(0, TILL);
    daemon.case.disk.turns(SHOP, Some(Does::Dawdles));
    let half_a_second = hive_core::time::Duration::from_millis(500).expect("a time");
    let by = Arc::default();
    lock(&daemon.hub).watch_checkouts(Arc::new(Moves {
        clock: daemon.case.own_clock().clone(),
        by: Arc::clone(&by),
    }));
    let said = Arc::default();
    daemon.kept.writer = Arc::new(Handled {
        answers: Box::new(move || *by.lock().expect("a time") = Some(half_a_second)),
        within: None,
        said: Arc::clone(&said),
        ..Handled::over(Arc::clone(&daemon.writer))
    });
    let ticked = tick(&mut daemon.importer, &mut daemon.kept);
    assert_eq!(ticked.left.len(), 2, "the premise");
    daemon.case.is_back(TILL);
    let before = daemon.case.own_clock().now();
    assert!(ticks_again(&ticked, &daemon.kept, false));
    let went = daemon.case.own_clock().now().since(before);
    assert_eq!(went, Some(half_a_second), "it asked while it waited");
    let said = said.lock().expect("what it said").clone();
    assert_eq!(said, [Duration::from_millis(500)]);
    let looked = look_again(&mut daemon.importer, &mut daemon.kept);
    assert_eq!((looked.parts > 0, looked.left.len()), (true, 1));
    daemon.case.disk.turns(SHOP, None);
    daemon.case.is_at_rest();
}

/// Some folders hang and another one answers a moment later. The importer waits for that one, whichever it asks last.
#[test]
fn folders_that_hang_do_not_end_the_wait_for_one_that_answers() {
    let gone = ["/work/a", "/work/b", "/work/c"];
    for round in 0..8 {
        let mut daemon = Daemon::new("import-left-hang-beside");
        for (n, folder) in (0..).zip(gone) {
            daemon.case.disk.turns(folder, Some(Does::Hangs));
            daemon.writes_another(n, folder);
        }
        daemon.case.disk.turns(SHOP, Some(Does::Dawdles));
        let disk = Arc::clone(&daemon.case.disk);
        daemon.kept.writer = Arc::new(Handled {
            answers: Box::new(move || disk.turns(SHOP, None)),
            ..Handled::over(Arc::clone(&daemon.writer))
        });
        assert_eq!(ticks_at_once(&mut daemon), (2, 1), "round {round}");
        for folder in gone {
            daemon.case.disk.turns(folder, None);
        }
        daemon.case.is_at_rest();
    }
}
