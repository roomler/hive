//! The importer as a part of the daemon: its keeper writes through the writer of a hub over a store
//! in memory, and its start, where it fails, is said while the part goes on.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_core::clock::{Clock, SimulatedClock};
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use hive_store::contract::{Counts, Difference, MemoryStore, Page, ReadError, Stored};
use hive_store::contract::{Position, StoreId};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline as Bound;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::hub::testing::hub_with;
use crate::daemon::hub::{Hub, NotWritten};
use crate::daemon::keep::{InMemory, QUEUE_OF_JOBS};
use crate::daemon::live::Watch;
use crate::daemon::parts::{self, Log as _};
use crate::daemon::served::{PartJob, QUIET, Through};
use crate::daemon::sources::pause;
use crate::import::folders;

/// The port of the daemon of a test, which no part of these tests serves on.
const PORT: u16 = 9;

/// The bound of each wait of a test, which a test that passes does not reach.
const WAIT: Duration = Duration::from_secs(30);

/// The hub of a test, under its lock.
fn lock(hub: &Mutex<Hub<MemoryStore>>) -> MutexGuard<'_, Hub<MemoryStore>> {
    hub.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The log of a hub, whose one reader waits at its first read for the test ([`Held`]).
struct HeldLog<'a> {
    /// The hub.
    hub: &'a Mutex<Hub<MemoryStore>>,
    /// What the reader is given, once.
    held: Mutex<Option<Held>>,
}

/// What a held reader says and waits for: that its first read began, the word of the test that
/// lets it end, and that the reader went.
struct Held {
    began: mpsc::Sender<()>,
    released: mpsc::Receiver<()>,
    gone: mpsc::Sender<()>,
}

impl parts::Log for HeldLog<'_> {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        let held = self
            .held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| io::Error::other("the held log gives one reader"))?;
        Ok(Box::new(HeldReader {
            inner: self.hub.reader()?,
            held,
            reads: std::cell::Cell::new(0),
        }))
    }

    fn watch(&self) -> Watch {
        self.hub.watch()
    }

    fn known(&self) -> parts::Known {
        self.hub.known()
    }
}

/// A reader whose first read says that it began, waits for the word of the test, and gives an
/// empty page that says the log holds more; every later read is that of the log. It says when it
/// goes.
struct HeldReader {
    inner: Box<dyn Reader>,
    held: Held,
    reads: std::cell::Cell<usize>,
}

impl Drop for HeldReader {
    fn drop(&mut self) {
        let _ = self.held.gone.send(());
    }
}

impl Reader for HeldReader {
    fn store(&self) -> StoreId {
        self.inner.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reads.set(self.reads.get() + 1);
        if self.reads.get() > 1 {
            return self.inner.read(scope, after, limit);
        }
        let _ = self.held.began.send(());
        let _ = self.held.released.recv_timeout(WAIT);
        Ok(Page {
            entries: Vec::new(),
            until: None,
            more: true,
        })
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.inner.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.inner.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.inner.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.inner.run_named(project, name)
    }
}

/// The recorded transcript of the fixtures of the adapter of Claude Code.
fn recorded() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("hive-claude")
            .join("fixtures")
            .join("transcripts")
            .join("first-session")
            .join("transcript.jsonl"),
    )
    .expect("the recorded transcript reads")
}

/// The harness's id of the session of `recorded`, from its first line.
fn session_of(recorded: &[u8]) -> String {
    let first: Value = serde_json::from_slice(
        recorded
            .split(|&byte| byte == b'\n')
            .next()
            .expect("a first line"),
    )
    .expect("the first line is JSON");
    first["sessionId"]
        .as_str()
        .expect("the line names its session")
        .to_owned()
}

/// A hub over a store in memory and the writer of the parts through it.
fn hub() -> (Arc<Mutex<Hub<MemoryStore>>>, Arc<dyn Write>) {
    let hub = Arc::new(Mutex::new(hub_with(13, |parts, _| Hub::new(parts)).hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    (hub, writer)
}

/// The keeper of the importer over `hub`, with a reader of its own.
fn keeper(hub: &Arc<Mutex<Hub<MemoryStore>>>, writer: &Arc<dyn Write>) -> Keeper {
    Keeper {
        writer: Arc::clone(writer),
        reader: Some(hub.reader().expect("the log opens a reader")),
        stopping: Arc::default(),
        clock: lock(hub).clock(),
        handed: false,
    }
}

/// Every event of the log of `hub`, as its text says it, in its order.
fn logged(hub: &Arc<Mutex<Hub<MemoryStore>>>) -> Vec<Value> {
    let reader = hub.reader().expect("the log opens a reader");
    let page = reader.read(&Scope::All, None, PAGE).expect("the log reads");
    assert!(!page.more, "the log of a test fits on one page");
    page.entries
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Event(stored) => {
                Some(serde_json::from_str(stored.text.get()).expect("a text is JSON"))
            }
            Entry::Left { .. } => None,
        })
        .collect()
}

/// How many events of each kind from each source `events` hold.
fn counted(events: &[Value]) -> BTreeMap<(String, String), usize> {
    let mut counts = BTreeMap::new();
    for event in events {
        let kind = event["kind"].as_str().expect("a kind").to_owned();
        let source = event["source"].as_str().expect("a source").to_owned();
        *counts.entry((kind, source)).or_default() += 1;
    }
    counts
}

/// A home of the test whose list names its folder `projects`, which holds `recorded` as the
/// transcript of its session in the folder of one project: the home and the path of the
/// transcript.
fn listed(name: &str, recorded: &[u8]) -> (Home, PathBuf) {
    let home = Home::new(name).expect("a home of the test");
    let projects = home.folder().join("projects");
    let path = projects
        .join("p-one")
        .join(format!("{}.jsonl", session_of(recorded)));
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
    std::fs::write(&path, recorded).expect("the transcript is written");
    assert!(folders::add(home.folder(), "claude-code", &projects).expect("the list is written"));
    (home, path)
}

/// The bytes and the lines of `recorded` up to the end of its first part, of
/// [`PART_LINES_MOST`](crate::import::follow::PART_LINES_MOST) lines.
fn first_part(recorded: &[u8]) -> (usize, usize) {
    let most = crate::import::follow::PART_LINES_MOST;
    let end = recorded
        .iter()
        .enumerate()
        .filter(|&(_, &byte)| byte == b'\n')
        .nth(most - 1)
        .map(|(at, _)| at + 1)
        .expect("the transcript is longer than one part");
    (end, most)
}

/// The progress of `events`, each as its `read` and its `lines`, in the order of the log.
fn progressed(events: &[Value]) -> Vec<(u64, u64)> {
    events
        .iter()
        .filter(|event| event["kind"] == "import.progressed")
        .map(|event| {
            assert_eq!(event["source"], "hive");
            let read = event["data"]["read"].as_u64().expect("a read");
            (read, event["data"]["lines"].as_u64().expect("lines"))
        })
        .collect()
}

/// The transcript imports through the writer of the store in the parts of the importer, each of
/// [`PART_LINES_MOST`](crate::import::follow::PART_LINES_MOST) lines at most: its events, filed in
/// the run that the ingest opens around its session, the progress that the tick writes, with its
/// first part, and the progress at the end of the file, which the stop writes and a start that
/// follows reads back from the log.
#[test]
fn a_transcript_imports_through_the_writer_with_its_progress() {
    let recorded = recorded();
    let lines = recorded.iter().filter(|&&byte| byte == b'\n').count();
    let parts = lines.div_ceil(crate::import::follow::PART_LINES_MOST);
    assert!(
        recorded.len() <= crate::import::follow::PART_MOST,
        "the parts are cut by their lines"
    );
    let (home, _) = listed("import-part-writes", &recorded);
    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    let mut started = Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let ticked = started.tick(&mut kept);
    assert!(ticked.said.is_empty(), "{:?}", ticked.said);
    assert_eq!(
        ticked.parts, parts as u64,
        "the transcript is {parts} parts"
    );
    let events = logged(&hub);
    let counts = counted(&events);
    let of = |kind: &str, source: &str| {
        counts
            .get(&(kind.to_owned(), source.to_owned()))
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(of("session.started", "transcript_import"), 1, "{counts:?}");
    assert_eq!(of("turn.started", "transcript_import"), 4, "{counts:?}");
    assert_eq!(
        of("model_request.completed", "transcript_import"),
        7,
        "{counts:?}"
    );
    assert_eq!(
        of("run.started", "hive"),
        1,
        "the ingest opens the run: {counts:?}"
    );
    // The first progress of the transcript is due at once, and comes with the first part; the
    // others wait for the minute of the progress, or for the stop.
    let (end, first) = first_part(&recorded);
    assert_eq!(
        progressed(&events),
        [(end as u64, first as u64)],
        "the tick writes the progress of its first part: {counts:?}"
    );
    let progress = events
        .iter()
        .find(|event| event["kind"] == "import.progressed")
        .expect("a progress");
    assert_eq!(progress["data"]["transcript"], json!(session_of(&recorded)));
    // The stop writes the progress that waits: the end of the file.
    let stopped = started.stop(&mut kept);
    assert!(stopped.said.is_empty(), "{:?}", stopped.said);
    assert_eq!(
        progressed(&logged(&hub)),
        [
            (end as u64, first as u64),
            (recorded.len() as u64, lines as u64)
        ],
        "the stop writes the progress at the end of the file"
    );
    // A start that follows reads the progress of the log once, through a reader of its own.
    let mut again = keeper(&hub, &writer);
    let restarted = Importer::claude_code(home.folder(), &mut again).expect("the importer starts");
    assert_eq!(
        restarted.progressed().0[&session_of(&recorded)]
            .followed
            .read,
        recorded.len() as u64
    );
    assert!(
        again.stored("import.progressed").is_err(),
        "the reader of the part goes once the log is read"
    );
}

/// The writer of a hub that counts the asks for a pass of the writer of shadow mode.
struct Asks {
    /// The writer through the hub.
    through: Arc<dyn Write>,
    /// The asks.
    asked: AtomicUsize,
}

impl Write for Asks {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.through.hand(handing)
    }

    fn ask_shadow(&self) {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.through.ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.through.flight()
    }
}

/// A tick of many parts asks once for a pass of the writer of shadow mode, at its end, and a part
/// does not ask on its own; a tick that handed no part of lines asks for none.
#[test]
fn a_tick_of_many_parts_asks_once_for_a_pass_of_shadow_mode() {
    let recorded = recorded();
    let lines = recorded.iter().filter(|&&byte| byte == b'\n').count();
    let parts = lines.div_ceil(crate::import::follow::PART_LINES_MOST);
    assert!(parts > 1, "the transcript is many parts");
    let (home, _) = listed("import-part-asks", &recorded);
    // A part handed on its own, through a hub of its own, does not ask.
    let (other, through_other) = hub();
    let mut alone = keeper(&other, &through_other);
    let part = importer::Part {
        harness: "claude-code",
        bytes: &recorded[..first_part(&recorded).0],
        resume: None,
    };
    alone
        .take(part, Box::new(|_| None))
        .expect("a part is taken");
    assert!(!logged(&other).is_empty(), "the part is kept");
    assert!(!lock(&other).shadow_due(), "a part does not ask for a pass");
    let (hub, through) = hub();
    let asks = Arc::new(Asks {
        through,
        asked: AtomicUsize::new(0),
    });
    let writer: Arc<dyn Write> = Arc::clone(&asks) as Arc<dyn Write>;
    let mut kept = keeper(&hub, &writer);
    let mut started = Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert!(!lock(&hub).shadow_due());
    let ticked = tick(&mut started, &mut kept);
    assert!(ticked.said.is_empty(), "{:?}", ticked.said);
    assert_eq!(ticked.parts, parts as u64);
    assert_eq!(
        asks.asked.load(Ordering::SeqCst),
        1,
        "a tick of {parts} parts asks once"
    );
    assert!(lock(&hub).shadow_due(), "the ask reaches the hub");
    let again = tick(&mut started, &mut kept);
    assert_eq!(again.parts, 0, "nothing more to read");
    assert_eq!(
        asks.asked.load(Ordering::SeqCst),
        1,
        "a tick that handed no part of lines asks for none"
    );
    started.stop(&mut kept);
    assert_eq!(
        asks.asked.load(Ordering::SeqCst),
        1,
        "the progress of the stop asks for none"
    );
}

/// An input whose progress cannot be made appends nothing of what the adapter gave: the events of
/// a part and its progress are one batch.
#[test]
fn a_part_whose_progress_fails_appends_nothing() {
    let recorded = recorded();
    let (hub, writer) = hub();
    let handed = writer.hand(Handing {
        harness: "claude-code".to_owned(),
        source: Source::TranscriptImport,
        bytes: recorded,
        resume: None,
        adding: Box::new(|_| Err(StoreError::new("the progress fails, as a test"))),
    });
    assert!(handed.is_err());
    assert!(logged(&hub).is_empty(), "nothing of the batch is appended");
    let other = writer.hand(Handing {
        harness: "no-such-harness".to_owned(),
        source: Source::TranscriptImport,
        bytes: Vec::new(),
        resume: None,
        adding: Box::new(|_| Ok(Vec::new())),
    });
    let Err(not) = other else {
        panic!("no adapter reads a harness of that name");
    };
    assert!(not.to_string().contains("no-such-harness"), "{not}");
}

/// Once the daemon stops, the keeper refuses each part of lines, so that a tick under way ends,
/// and takes a progress alone, the one that the stop of the importer writes.
#[test]
fn a_stopping_keeper_refuses_a_part_of_lines_and_takes_a_progress_alone() {
    let recorded = recorded();
    let session = session_of(&recorded);
    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    kept.stopping.store(true, Ordering::SeqCst);
    let lines = importer::Part {
        harness: "claude-code",
        bytes: &recorded,
        resume: None,
    };
    assert!(kept.take(lines, Box::new(|_| None)).is_err());
    assert!(logged(&hub).is_empty());
    let body = json!({
        "harness": "claude-code", "transcript": session, "resume": null,
        "read": 0, "head": null, "lines": 0, "skipped": 0,
    });
    let alone = importer::Part {
        harness: "claude-code",
        bytes: &[],
        resume: None,
    };
    kept.take(alone, Box::new(move |_| Some(body)))
        .expect("a progress alone is taken");
    let events = logged(&hub);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["kind"], "import.progressed");
}

/// Through the keeper, a part and its progress are one batch: a progress that does not read as one
/// drops the events of the part with it.
#[test]
fn through_the_keeper_a_part_and_its_progress_are_one_batch() {
    let recorded = recorded();
    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    let lines = importer::Part {
        harness: "claude-code",
        bytes: &recorded,
        resume: None,
    };
    let taken = kept.take(lines, Box::new(|_| Some(json!({"no": "progress"}))));
    assert!(
        taken.is_err(),
        "a progress that does not read drops the batch"
    );
    assert!(logged(&hub).is_empty(), "nothing of the part is appended");
}

/// The keeper gives way to the jobs of the hub: it hands a part of lines only once the writer holds
/// none of them and the hub has handed it none for the quiet, on the clock of the daemon, and the
/// part is then kept.
#[test]
fn the_keeper_hands_a_part_once_the_jobs_of_the_hub_are_answered_and_quiet() {
    let recorded = recorded();
    let (hub, writer) = hub();
    let running = lock(&hub)
        .hand_over(|store| InMemory::start(store, QUEUE_OF_JOBS))
        .expect("the keeper starts");
    // A reader opened before the writer is held, as the opening of one is a job of the writer.
    let early = hub.reader().expect("the log opens a reader");
    // The clock of the keeper, which the test moves, at the time of the hub's own.
    let at = lock(&hub).clock().now();
    let clock = Arc::new(SimulatedClock::new(at));
    let mut kept = keeper(&hub, &writer);
    kept.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    // A write of the hub holds the writer until the test lets it go.
    let (began, beginning) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let held = lock(&hub)
        .write(Box::new(move |_| {
            let _ = began.send(());
            let _ = released.recv_timeout(WAIT);
            Ok(())
        }))
        .expect("the keeper takes the write");
    beginning
        .recv_timeout(WAIT)
        .expect("the write holds the writer");
    let flight = writer.flight();
    let taking = thread::spawn(move || {
        let lines = importer::Part {
            harness: "claude-code",
            bytes: &recorded,
            resume: None,
        };
        kept.take(lines, Box::new(|_| None))
    });
    let bound = Bound::after(WAIT);
    while flight.watching() == 0 {
        if bound.passed() {
            let _ = release.send(());
            panic!("the keeper does not give way to the write of the hub that the writer holds");
        }
        pause(Duration::from_millis(5));
    }
    release.send(()).expect("the write waits for the test");
    let answered = held.kept_now();
    lock(&hub).written(answered).expect("the write is kept");
    // The write is answered, but the hub handed it within the quiet: the keeper still waits.
    while flight.watch().borrow().jobs > 0 {
        assert!(!bound.passed(), "the write of the hub is answered");
        pause(Duration::from_millis(5));
    }
    pause(QUIET * 2);
    let page = early.read(&Scope::All, None, PAGE).expect("the log reads");
    assert!(
        page.entries.is_empty() && !taking.is_finished(),
        "nothing of the part is handed within the quiet after the last job of the hub"
    );
    let _ = clock.advance(hive_core::time::Duration::from_millis(50).expect("a duration"));
    taking
        .join()
        .expect("the thread of the keeper ends")
        .expect("the part is kept once the quiet has passed");
    let counts = counted(&logged(&hub));
    assert_eq!(
        counts.get(&(
            "model_request.completed".to_owned(),
            "transcript_import".to_owned()
        )),
        Some(&7),
        "{counts:?}"
    );
    running.stop().expect("the keeper stops");
}

/// The log of a hub whose one reader was opened before the test held the writer, as the opening of
/// a reader is a job of the writer.
struct OpenedLog<'a> {
    /// The hub.
    hub: &'a Mutex<Hub<MemoryStore>>,
    /// The reader, given once.
    reader: Mutex<Option<Box<dyn Reader>>>,
}

impl parts::Log for OpenedLog<'_> {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        self.reader
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .ok_or_else(|| io::Error::other("the opened log gives one reader"))
    }

    fn watch(&self) -> Watch {
        self.hub.watch()
    }

    fn known(&self) -> parts::Known {
        self.hub.known()
    }
}

/// The stop wakes a keeper that gives way to a job of the hub that the writer holds: the keeper
/// finds the stop at once and refuses its part, and the thread of the importer ends within the
/// grace of the stop while the job still holds the writer, where with no wake it would wait for
/// that job's answer, or for [`GIVE_WAY_MOST`]. The job holds the writer for [`WAIT`] at most,
/// longer than the grace.
#[test]
fn the_stop_wakes_a_keeper_that_gives_way_to_a_job_of_the_hub() {
    let recorded = recorded();
    let (home, _) = listed("import-part-wake", &recorded);
    let (hub, writer) = hub();
    let running = lock(&hub)
        .hand_over(|store| InMemory::start(store, QUEUE_OF_JOBS))
        .expect("the keeper starts");
    let log = OpenedLog {
        hub: &hub,
        reader: Mutex::new(Some(hub.reader().expect("the log opens a reader"))),
    };
    let clock: Arc<dyn Clock> = lock(&hub).clock();
    let (diagnostics, queue) = Diagnostics::new();
    // A write of the hub holds the writer until the test lets it go.
    let (began, beginning) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let held = lock(&hub)
        .write(Box::new(move |_| {
            let _ = began.send(());
            let _ = released.recv_timeout(WAIT);
            Ok(())
        }))
        .expect("the keeper takes the write");
    beginning
        .recv_timeout(WAIT)
        .expect("the write holds the writer");
    let flight = writer.flight();
    let mut import = Import::default();
    import
        .start(&parts::With {
            home: home.folder(),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: PORT,
            log: &log,
            grace: WAIT / 3,
        })
        .expect("the start of the daemon goes on");
    let bound = Bound::after(WAIT);
    while flight.watching() == 0 {
        if bound.passed() {
            let _ = release.send(());
            panic!("the keeper does not give way to the write of the hub that the writer holds");
        }
        pause(Duration::from_millis(5));
    }
    import.stop();
    let said = queue.taken();
    let ended = !import.is_on() && !said.contains("did not end within the grace");
    // The write holds the writer for longer than the grace: a stop that ended within it ended
    // while the write held the writer.
    let _ = release.send(());
    let answered = held.kept_now();
    lock(&hub).written(answered).expect("the write is kept");
    assert!(
        ended,
        "the stop wakes the keeper, and the importer ends while the write holds the writer: {said}"
    );
    assert!(
        counted(&logged(&hub))
            .keys()
            .all(|(_, source)| source != "transcript_import"),
        "the keeper refuses the part once the daemon stops"
    );
    running.stop().expect("the keeper stops");
}

/// The stop waits for the thread of the importer no longer than the grace of the stop, even where
/// the start of the importer still reads the log, and that read then ends at its next page: the
/// importer does not start, and says so.
#[test]
fn the_stop_waits_for_the_start_of_the_importer_no_longer_than_its_grace() {
    let home = Home::new("import-part-grace").expect("a home of the test");
    let (hub, writer) = hub();
    let clock: Arc<dyn Clock> = lock(&hub).clock();
    let (diagnostics, queue) = Diagnostics::new();
    let (began, beginning) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let (gone, went) = mpsc::channel::<()>();
    let log = HeldLog {
        hub: &hub,
        held: Mutex::new(Some(Held {
            began,
            released,
            gone,
        })),
    };
    let mut import = Import::default();
    import
        .start(&parts::With {
            home: home.folder(),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: PORT,
            log: &log,
            grace: Duration::ZERO,
        })
        .expect("the start of the daemon goes on");
    beginning
        .recv_timeout(WAIT)
        .expect("the importer reads the log at its start");
    // The read waits for the test, and the stop goes on without the thread once its grace passed.
    import.stop();
    assert!(!import.is_on());
    let mut said = queue.taken();
    assert!(
        said.contains("did not end within the grace of the stop, 0 ms"),
        "{said}"
    );
    release.send(()).expect("the read waits for the test");
    went.recv_timeout(WAIT)
        .expect("the read of the log ends, and its reader goes");
    let bound = Bound::after(WAIT);
    while !said.contains("the importer of transcripts did not start") {
        assert!(
            !bound.passed(),
            "the importer says that it did not start: {said}"
        );
        pause(Duration::from_millis(5));
        said.push_str(&queue.taken());
    }
    assert!(said.contains("the daemon stops"), "{said}");
    assert!(
        logged(&hub).is_empty(),
        "the importer wrote nothing: {said}"
    );
}

/// An importer whose memory in the home does not read does not start: the daemon says so and goes
/// on, and the part stops as one that started.
#[test]
fn an_importer_that_does_not_start_is_said_and_the_start_goes_on() {
    let home = Home::new("import-part-off").expect("a home of the test");
    let memory = home.folder().join(folders::FOLDER);
    std::fs::create_dir_all(&memory).expect("the folder is made");
    std::fs::write(memory.join("claude-code.memory"), "no memory").expect("the file is written");
    let (hub, writer) = hub();
    let clock: Arc<dyn Clock> = lock(&hub).clock();
    let (diagnostics, queue) = Diagnostics::new();
    let mut import = Import::default();
    import
        .start(&parts::With {
            home: home.folder(),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: PORT,
            log: &*hub,
            grace: WAIT,
        })
        .expect("the start of the daemon goes on");
    import.stop();
    assert!(!import.is_on());
    let said = queue.taken();
    assert!(
        said.contains("the importer of transcripts did not start")
            && said.contains("does not read as a memory"),
        "{said}"
    );
}

/// The daemon starts the importer among its parts, after the export. The list is shared
/// (`parts.rs`): a block adds the line of its own part, so the test holds the place of the
/// importer and not the whole list.
#[test]
fn the_daemon_names_the_importer_among_its_parts() {
    let names: Vec<&str> = parts::parts().iter().map(|part| part.name()).collect();
    let export = names.iter().position(|named| *named == "export");
    let import = names.iter().position(|named| *named == "import");
    assert_eq!(
        names.iter().filter(|named| **named == "import").count(),
        1,
        "the importer is named once: {names:?}"
    );
    assert!(
        export.is_some() && export < import,
        "the importer starts after the export: {names:?}"
    );
}
