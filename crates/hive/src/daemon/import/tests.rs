//! The importer as a part of the daemon: its keeper writes through the writer of a hub over a store
//! in memory, and its start, where it fails, is said while the part goes on.

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_api::contract::door::Token;
use hive_core::clock::{Clock, SimulatedClock};
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use hive_core::place::{Spelling, System};
use hive_store::contract::{Counts, Difference, MemoryStore, Page, ReadError, Stored};
use hive_store::contract::{Position, Scope, StoreId};
use hive_store::ingest::attribute::Declarations;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline as Bound;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::hub::testing::{Noted, PORT as SERVED, hub_with};
use crate::daemon::hub::{Checkouts, Hub, NotWritten, Request};
use crate::daemon::keep::{InMemory, QUEUE_OF_JOBS};
use crate::daemon::launched::conversation;
use crate::daemon::launched::part::SESSIONS;
use crate::daemon::live::Watch;
use crate::daemon::parts::{self, Log as _};
use crate::daemon::picture::tests::{Case, Does};
use crate::daemon::router::{NoPolicies, Policies};
use crate::daemon::served::{PartJob, QUIET, Through};
use crate::daemon::sources::pause;
use crate::daemon::waits::{BOUNDS, Waits};
use crate::import::folders;

mod left;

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
    recording("first-session")
}

/// The transcript that the recording `name` holds.
fn recording(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("hive-claude")
            .join("fixtures")
            .join("transcripts")
            .join(name)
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
        refused: false,
        known: BTreeMap::new(),
        // A home of no list, whose looks read no records; a test of the records sets its own.
        home: std::env::temp_dir().join("hive-daemon-import-no-home"),
        conversations: Conversations::default(),
        beside: beside(Path::new("/home/dev/.hive")),
        names: vec!["sample-node".to_owned()],
        looks: folders::Looks::default(),
        ticks: 0,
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

/// The transcript of a session that Hive launched on a profile whose folder is not on the list imports whole,
/// and nothing of a session that was started by hand beside it does: not its lines, and not its id.
#[test]
fn a_session_that_hive_launched_imports_beside_the_list_and_none_that_was_started_by_hand() {
    let recorded = recorded();
    let (home, launched) = listed("import-part-launched", &recorded);
    let projects = home.folder().join("projects");
    assert!(folders::remove(home.folder(), "claude-code", &projects).expect("the list is written"));
    let session = session_of(&recorded);
    let by_hand = "0f6c1a52-3b9e-4d07-8a1f-5c2e7b9d4a60";
    let text = String::from_utf8(recorded.clone()).expect("a text");
    let beside = launched.with_file_name(format!("{by_hand}.jsonl"));
    std::fs::write(beside, text.replace(&session, by_hand)).expect("the transcript is written");

    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    kept.home = home.folder().to_owned();
    let mut started = Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let ticked = tick(&mut started, &mut kept);
    assert_eq!(
        (ticked.parts, ticked.said),
        (0, Vec::new()),
        "nobody launched it yet"
    );
    conversation::keep(&home.folder().join(SESSIONS).join(&session), home.folder())
        .expect("the launch keeps the profile");
    let ticked = tick(&mut started, &mut kept);
    assert!(ticked.said.is_empty(), "{:?}", ticked.said);
    let events = logged(&hub);
    let requests = counted(&events)
        .get(&(
            "model_request.completed".to_owned(),
            "transcript_import".to_owned(),
        ))
        .copied();
    assert_eq!(requests, Some(7), "what it cost is counted");
    let log = serde_json::to_string(&events).expect("a text");
    assert!(log.contains(&session) && !log.contains(by_hand));
    // A home whose sessions do not list says nothing else of those that it launched.
    let sessions = home.folder().join(SESSIONS);
    std::fs::rename(&sessions, home.folder().join("aside")).expect("they go");
    std::fs::write(&sessions, "no folder").expect("a file in their place");
    tick(&mut started, &mut kept);
    let places = crate::import::find::of(home.folder(), "claude-code").expect("an importer runs");
    let found = places.find(&session);
    assert!(
        matches!(found, crate::import::find::Finding::At(_)),
        "{found:?}"
    );
    assert_eq!(
        places.find(by_hand),
        crate::import::find::Finding::NoneListed
    );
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

/// A run that was only imported says of each of its agents that the time of its tools is not known,
/// from the lines of a transcript to the answer of the API: the import writes no call, though the
/// transcript holds calls. Once a hook saw one of them, the time is known.
#[test]
fn a_run_that_was_only_imported_says_that_the_time_of_its_tools_is_not_known() {
    let recorded = recorded();
    let (home, _) = listed("import-part-time", &recorded);
    // The clock of the daemon stands days after the last line of the transcript.
    let (hub, writer) = hub_at(&Arc::new(SimulatedClock::new(minute(0))));
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert!(tick(&mut importer, &mut kept).parts > 0, "it is read");
    let host = format!("127.0.0.1:{SERVED}");
    let bearer = format!("Bearer {}", Token::from_bytes([7; 32]).as_str());
    let get = |path: &str| -> Value {
        let answer = lock(&hub).handle(&Request {
            method: "GET",
            path,
            query: "",
            headers: &[("Host", host.as_str()), ("Authorization", bearer.as_str())],
            body: b"",
        });
        assert_eq!(answer.status, 200, "GET {path}");
        serde_json::from_slice(&answer.body).expect("an answer is JSON")
    };
    let times = || -> Vec<Value> {
        let runs = get("/v1/runs");
        let run = runs["items"][0]["run"]["id"].as_str().expect("a run");
        let tree = get(&format!("/v1/runs/{run}/tree"));
        let agents = tree["item"]["agents"].as_array().expect("agents");
        agents.iter().map(|agent| agent["time"].clone()).collect()
    };
    let imported = times();
    assert!(!imported.is_empty(), "the run has an agent");
    for time in &imported {
        let part = |name: &str| time[name].as_u64().expect("a span");
        assert_eq!(time["tools_unknown"], true, "{time}");
        assert_eq!(part("tools"), 0, "{time}");
        assert_eq!(part("model") + part("waiting"), part("total"), "{time}");
    }
    assert_ne!(imported[0]["model"], 0, "its requests took their time");

    let seen = |name: &str| {
        let input = json!({
            "hook_event_name": name, "session_id": session_of(&recorded), "cwd": "/work/shop",
            "prompt_id": "9c0f1f0e-54b5-4c1c-8f7e-0c1a52d7be11", "tool_name": "Read",
            "tool_use_id": "toolu_seen", "tool_input": {}, "tool_response": {},
        });
        writer
            .hand(Handing {
                harness: "claude-code".to_owned(),
                source: Source::Hook,
                bytes: serde_json::to_vec(&input).expect("a hook"),
                file: None,
                resume: None,
                adding: Box::new(|_| Ok(Vec::new())),
            })
            .expect("the hook is taken");
    };
    seen("PreToolUse");
    seen("PostToolUse");
    assert_eq!(times()[0].get("tools_unknown"), None, "one call has a time");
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

    fn looked(&self, look: Look) {
        self.through.looked(look);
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
        file: None,
        resume: None,
        adding: Box::new(|_| Err(StoreError::new("the progress fails, as a test"))),
    });
    assert!(handed.is_err());
    assert!(logged(&hub).is_empty(), "nothing of the batch is appended");
    let other = writer.hand(Handing {
        harness: "no-such-harness".to_owned(),
        source: Source::TranscriptImport,
        bytes: Vec::new(),
        file: None,
        resume: None,
        adding: Box::new(|_| Ok(Vec::new())),
    });
    let Err(not) = other else {
        panic!("no adapter reads a harness of that name");
    };
    assert!(not.to_string().contains("no-such-harness"), "{not}");
}

/// Checkouts of a test, none of which holds a folder, which note each folder that they are asked about.
#[derive(Default)]
struct NoCheckouts(Mutex<Vec<String>>);

impl NoCheckouts {
    /// The folders that they were asked about, each once.
    fn asked(&self) -> BTreeSet<String> {
        let asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.iter().cloned().collect()
    }
}

impl Checkouts for NoCheckouts {
    fn below(&self, folder: &Folder) -> Option<Arc<dyn Declarations>> {
        let mut asked = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push(folder.as_str().to_owned());
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }
}

/// The recorded transcript with the folder `folder` in the place of each that it names.
fn recorded_in(folder: &str) -> Vec<u8> {
    all_in(folder, &recorded())
}

/// The lines of `recorded`, all in `folder`.
fn all_in(folder: &str, recorded: &[u8]) -> Vec<u8> {
    let lines = recorded
        .split(|&byte| byte == b'\n')
        .filter(|line| !line.is_empty());
    let mut told = Vec::new();
    for line in lines {
        let mut line: Value = serde_json::from_slice(line).expect("a line is JSON");
        if let Some(cwd) = line.get_mut("cwd") {
            *cwd = json!(folder);
        }
        told.extend(line.to_string().into_bytes());
        told.push(b'\n');
    }
    told
}

/// The folders of a transcript are asked for beside the home that the daemon gives the part, which may
/// lie on a share.
#[test]
fn the_keeper_asks_beside_the_home_that_the_daemon_gives() {
    let (hub, writer) = hub();
    let clock: Arc<dyn Clock> = lock(&hub).clock();
    let (diagnostics, _queue) = Diagnostics::new();
    for home in [r"\\cedar\work\dev\.hive", "/net/cedar/dev/.hive"] {
        let with = parts::With {
            home: Path::new(home),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: PORT,
            log: &*hub,
            grace: WAIT,
        };
        let reader = hub.reader().expect("a reader");
        let kept = Keeper::of(&with, reader, &Arc::default());
        assert_eq!(kept.beside.as_str(), home);
    }
}

/// The log keeps what the file system said of a folder when its workspace was recorded. The writer of
/// shadow mode reads the way to it anew at the next start: a folder that was gone then is asked about
/// where it is back, and one that a link has led to another machine since is not.
#[test]
fn a_recorded_folder_is_asked_about_by_the_way_to_it_that_stands_now() {
    let home = r"C:\home";
    let named = r"C:\work\shop";
    let still = || Noted::new(System::Windows, &[]);
    let moved = || Noted::new(System::Windows, &[(r"C:\work", r"\\cedar\work")]);
    let near = || Noted::new(System::Windows, &[(r"C:\work", r"D:\work")]);
    type Files = Arc<dyn hive_store::ingest::places::Resolve>;
    let gone: Files = Arc::new(hive_store::ingest::places::Unresolved);
    for (then, now, found) in [
        (Arc::new(still()) as Files, still(), Some(named)),
        (Arc::clone(&gone), still(), Some(named)),
        (Arc::new(still()), near(), Some(r"D:\work\shop")),
        (Arc::new(still()), moved(), None),
        (gone, moved(), None),
    ] {
        let (hub, writer) = hub();
        lock(&hub).resolve_on(then);
        let mut kept = keeper(&hub, &writer);
        kept.beside = beside(Path::new(home));
        let part = importer::Part {
            harness: "claude-code",
            bytes: &recorded_in(named),
            resume: None,
        };
        kept.take(part, Box::new(|_| None))
            .expect("a part is taken");

        let (checkouts, now) = (Arc::new(NoCheckouts::default()), Arc::new(now));
        lock(&hub).resolve_on(Arc::clone(&now) as _);
        lock(&hub).watch_checkouts(Arc::clone(&checkouts) as _);
        let waiting = lock(&hub)
            .decide_shadow()
            .expect("the keeper takes the pass");
        let _ = lock(&hub).written(waiting.kept_now());
        let asked_about: BTreeSet<String> = found.into_iter().map(str::to_owned).collect();
        assert_eq!(
            checkouts.asked(),
            asked_about,
            "look at Asks::ask in router.rs"
        );
        let asked = now.asked();
        assert!(
            !asked.iter().any(|path| path.contains("cedar")),
            "{asked:?}"
        );
    }
}

/// A folder that a transcript names is asked for only where it lies on this node or on the share of
/// the home, read through the links on its way: no other is asked of the file system, nor of the
/// registry for its checkout, by the import or by the pass of shadow mode at the next start, and the
/// workspace is recorded by its spelling alone.
#[test]
fn a_folder_that_a_transcript_names_is_asked_for_beside_the_home_alone() {
    let windows = [
        (r"C:\work\away", r"\\cedar\work"),
        (r"C:\work\near", r"D:\near"),
    ];
    let linux = [("/work/away", "/net/cedar"), ("/work/near", "/srv/near")];
    for (system, links, home, named, found) in [
        (
            System::Windows,
            windows,
            r"C:\home",
            r"C:\work\shop",
            Some(r"C:\work\shop"),
        ),
        (
            System::Windows,
            windows,
            r"C:\home",
            r"C:\work\near\shop",
            Some(r"D:\near\shop"),
        ),
        (
            System::Windows,
            windows,
            r"C:\home",
            r"\\cedar\work\shop",
            None,
        ),
        (
            System::Windows,
            windows,
            r"C:\home",
            r"C:\work\away\shop",
            None,
        ),
        (
            System::Windows,
            windows,
            r"\\cedar\work\dev",
            r"C:\work\away\shop",
            Some(r"\\cedar\work\shop"),
        ),
        (
            System::Windows,
            windows,
            r"\\cedar\home\dev",
            r"\\cedar\work\shop",
            None,
        ),
        (
            System::Linux,
            linux,
            "/home/dev",
            "/work/shop",
            Some("/work/shop"),
        ),
        (
            System::Linux,
            linux,
            "/home/dev",
            "/work/near/shop",
            Some("/srv/near/shop"),
        ),
        (System::Linux, linux, "/home/dev", "/net/cedar/shop", None),
        (System::Linux, linux, "/home/dev", "/work/away/shop", None),
    ] {
        let places = Arc::new(Noted::new(system, &links));
        let taken = |checkouts: Option<&Arc<NoCheckouts>>| {
            let (hub, writer) = hub();
            lock(&hub).resolve_on(Arc::clone(&places) as _);
            if let Some(checkouts) = checkouts {
                lock(&hub).watch_checkouts(Arc::clone(checkouts) as _);
            }
            let mut kept = keeper(&hub, &writer);
            kept.beside = beside(Path::new(home));
            let part = importer::Part {
                harness: "claude-code",
                bytes: &recorded_in(named),
                resume: None,
            };
            kept.take(part, Box::new(|_| None))
                .expect("a part is taken");
            hub
        };
        let checkouts = Arc::new(NoCheckouts::default());
        let hub = taken(Some(&checkouts));

        let events = logged(&hub);
        let mut workspaces = events
            .iter()
            .filter(|event| event["kind"] == "workspace.recorded")
            .map(|event| (&event["data"]["folder"], &event["data"]["resolved"]))
            .peekable();
        assert!(workspaces.peek().is_some(), "the workspace is recorded");
        for (folder, resolved) in workspaces {
            assert_eq!(
                (folder, resolved.as_str()),
                (&json!(named), found),
                "{named}, home {home}"
            );
        }
        let asked_about: BTreeSet<String> = found.iter().map(|&found| found.to_owned()).collect();
        assert_eq!(checkouts.asked(), asked_about, "{named}, home {home}");

        // The pass of the next start, whose writer remembers no question.
        let (again, hub) = (Arc::new(NoCheckouts::default()), taken(None));
        lock(&hub).watch_checkouts(Arc::clone(&again) as _);
        let waiting = lock(&hub)
            .decide_shadow()
            .expect("the keeper takes the pass");
        let _ = lock(&hub).written(waiting.kept_now());
        assert_eq!(again.asked(), asked_about, "{named}, home {home}");

        let spelt = |folder: &str| Spelling::of(system, &Folder::new(folder).expect("a folder"));
        for asked in places.asked() {
            assert!(
                !spelt(&asked).is_elsewhere(&spelt(home)),
                "{asked} was asked for {named}, home {home}"
            );
        }
    }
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
    let refused = kept.take(lines, Box::new(|_| None)).expect_err("a part");
    assert!(DaemonStops::is(&refused), "{refused}");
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

/// A writer over which the stop of the daemon comes as a part is on its way to the store.
struct Stops {
    /// The writer through the hub.
    through: Arc<dyn Write>,
    /// What the stop sets.
    stopping: Arc<AtomicBool>,
}

impl Write for Stops {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.stopping.store(true, Ordering::SeqCst);
        self.through.hand(handing)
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

/// A part of lines that the writer holds as the stop comes is dropped whole, with its progress, and the
/// keeper of the next start takes it as if it had never been handed. A progress alone is kept.
#[test]
fn a_part_under_way_at_the_stop_is_dropped_and_taken_again() {
    let recorded = recorded();
    let session = session_of(&recorded);
    let body = json!({
        "harness": "claude-code", "transcript": session, "resume": null,
        "read": 0, "head": null, "lines": 0, "skipped": 0,
    });
    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    kept.writer = Arc::new(Stops {
        through: Arc::clone(&writer),
        stopping: Arc::clone(&kept.stopping),
    });
    let part = |bytes| importer::Part {
        harness: "claude-code",
        bytes,
        resume: None,
    };
    let progress = body.clone();
    let refused = kept
        .take(part(&recorded), Box::new(move |_| Some(progress)))
        .expect_err("the daemon stops");
    assert!(DaemonStops::is(&refused), "{refused}");
    assert!(kept.refused, "the look of the tick is not whole");
    assert!(logged(&hub).is_empty(), "nothing of the part is appended");
    let progress = body.clone();
    kept.take(part(&[]), Box::new(move |_| Some(progress)))
        .expect("a progress alone is taken");
    assert_eq!(logged(&hub).len(), 1);

    let mut next = keeper(&hub, &writer);
    next.take(part(&recorded), Box::new(move |_| Some(body)))
        .expect("the next start takes the part");
    assert!(logged(&hub).len() > 2, "its events are there");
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
    let refused = kept
        .take(lines, Box::new(|_| Some(json!({"no": "progress"}))))
        .expect_err("a progress that does not read drops the batch");
    assert!(!DaemonStops::is(&refused), "{refused}");
    assert!(logged(&hub).is_empty(), "nothing of the part is appended");
}

/// Nobody knows the folder of the session yet, so the hub takes its part later. The keeper tells the importer so by a word of
/// its own, and the look of the tick is no less whole for it. The next tick hands the same part, and it is kept.
#[test]
fn a_part_whose_folder_nobody_knows_is_handed_again_at_a_later_tick() {
    let recorded = recorded();
    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    let case = Case::with(["/work/shop"]);
    let home = Home::new("import-waits").expect("a home of the test");
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    lock(&hub).go_by(&case.picture, waits);
    let mut takes = || {
        let lines = importer::Part {
            harness: "claude-code",
            bytes: &recorded,
            resume: None,
        };
        let taken = kept.take(lines, Box::new(|_| None));
        case.is_at_rest();
        (taken.map(drop), kept.refused)
    };
    let (taken, is_refused) = takes();
    let not = taken.expect_err("nobody knows the folder");
    assert!(NotNow::is(&not) && !is_refused, "{not}");
    assert!(logged(&hub).is_empty(), "nothing of the part is appended");
    let (taken, is_refused) = takes();
    taken.expect("the folder is known");
    assert!(!logged(&hub).is_empty() && !is_refused);
}

/// Many transcripts may be left at once, and a keeper that gave way to the hub before it asked for each would come to the last
/// one minutes later. So it gives way for none that would be left again.
#[test]
fn the_keeper_gives_way_for_no_part_that_is_left_again() {
    let recorded = recorded_in("/work/shop");
    let (hub, writer) = hub();
    let running = lock(&hub)
        .hand_over(|store| InMemory::start(store, QUEUE_OF_JOBS))
        .expect("the keeper starts");
    let case = Case::with(["/work/shop"]);
    case.disk.turns("/work/shop", Some(Does::Hangs));
    let home = Home::new("import-left-again").expect("a home of the test");
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    lock(&hub).go_by(&case.picture, waits);
    let at = lock(&hub).clock().now();
    let clock = Arc::new(SimulatedClock::new(at));
    let mut kept = keeper(&hub, &writer);
    kept.clock = Arc::clone(&clock) as Arc<dyn Clock>;
    let takes = |kept: &mut Keeper| {
        let lines = importer::Part {
            harness: "claude-code",
            bytes: &recorded,
            resume: None,
        };
        let not = kept.take(lines, Box::new(|_| None)).map(drop);
        assert!(NotNow::is(&not.expect_err("nobody knows the folder")));
    };
    takes(&mut kept);
    // The hub handed a job just now, and the clock stands still.
    let write = lock(&hub).write(Box::new(|_| Ok(())));
    let answered = write.expect("the hub takes the write").kept_now();
    lock(&hub).written(answered).expect("the write is kept");
    let flight = writer.flight();
    assert!(flight.holds(clock.now()), "the premise");
    thread::scope(|scope| {
        let taking = scope.spawn(|| takes(&mut kept));
        let bound = Bound::after(WAIT);
        while !taking.is_finished() {
            if flight.watching() > 0 || bound.passed() {
                let _ = clock.advance(hive_core::time::Duration::from_millis(60_000).expect("one"));
                panic!("the keeper gives way for a part that is left again");
            }
            pause(Duration::from_millis(5));
        }
    });
    running.stop().expect("the keeper stops");
}

/// A session of which a line stands unread, since nobody knows the folder in it yet, is not read to its end. The look that leaves
/// the line is whole, and does not end the session. Once the line is read the session ends as any other.
#[test]
fn a_session_of_which_a_line_is_left_does_not_end_until_it_is_read() {
    let recorded = recorded_in("/work/shop");
    let (home, path) = listed("import-left-line", &recorded);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, through) = hub_at(&clock);
    let case = Case::with(["/work/shop", "/srv/till"]);
    let (waits, _) = Waits::open(home.folder(), BOUNDS);
    lock(&hub).go_by(&case.picture, waits);
    let looks = Arc::new(Looks {
        through,
        looks: Mutex::new(Vec::new()),
    });
    let writer: Arc<dyn Write> = Arc::clone(&looks) as Arc<dyn Write>;
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    // The parts that a tick read, how many sessions its look left, and how many ended after it.
    let mut ticks = |minutes: u64| {
        clock.set(minute(minutes));
        let parts = tick(&mut importer, &mut kept).parts;
        case.is_at_rest();
        let told = looks.looks.lock().unwrap_or_else(PoisonError::into_inner);
        let look = told.last().expect("a tick tells its look").clone();
        drop(told);
        assert!(look.whole, "at {minutes}");
        (parts > 0, look.left.len(), lose_quiet(&hub))
    };
    assert_eq!(ticks(0), (false, 1, 0), "nobody read its folder yet");
    assert_eq!(ticks(1), (true, 0, 0), "it is read");
    // A line in one more folder, two hours before the daemon reads it.
    let line = later_line(&recorded, "2030-01-10T06:00:00.000Z");
    let mut line: Value = serde_json::from_slice(&line).expect("a line is JSON");
    line["cwd"] = json!("/srv/till");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the transcript opens");
    std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes()).expect("a line");
    drop(file);
    assert_eq!(ticks(2), (false, 1, 0), "the line is left");
    assert_eq!(ticks(3), (true, 0, 0), "the line is read");
    assert_eq!(ticks(62), (false, 0, 0), "not an hour since it was read");
    assert_eq!(ticks(63), (false, 0, 1), "it is read to its end");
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

/// The log of a hub whose reader fails at its first read by a panic, as a bug of the importer
/// would.
struct PanickingLog<'a> {
    /// The hub.
    hub: &'a Mutex<Hub<MemoryStore>>,
}

impl parts::Log for PanickingLog<'_> {
    fn reader(&self) -> io::Result<Box<dyn Reader>> {
        Ok(Box::new(PanickingReader(self.hub.reader()?)))
    }

    fn watch(&self) -> Watch {
        self.hub.watch()
    }

    fn known(&self) -> parts::Known {
        self.hub.known()
    }
}

/// A reader whose every read of the log ends its thread by a panic; the rest is that of the log.
struct PanickingReader(Box<dyn Reader>);

impl Reader for PanickingReader {
    fn store(&self) -> StoreId {
        self.0.store()
    }

    fn read(
        &self,
        _scope: &Scope,
        _after: Option<&Position>,
        _limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        panic!("the read of the importer fails by a panic, as the test asks");
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.0.get(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.0.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.0.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.0.run_named(project, name)
    }
}

/// The writer of a hub that keeps what the part tells it of whether the importer runs.
struct Runs {
    /// The writer through the hub.
    through: Arc<dyn Write>,
    /// What the part told, in its order.
    told: Mutex<Vec<bool>>,
}

impl Write for Runs {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.through.hand(handing)
    }

    fn ask_shadow(&self) {
        self.through.ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.through.flight()
    }

    fn importing(&self, harness: &str, runs: bool) {
        self.told
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(runs);
        self.through.importing(harness, runs);
    }
}

/// An importer whose thread ends by a panic tells the hub that it stopped, as one that ends in
/// order does, so that no session that nothing sees waits for a whole look of an importer that is
/// gone (`daemon/unseen.rs`, The first looks).
#[test]
fn an_importer_whose_thread_ends_by_a_panic_tells_the_hub_that_it_stopped() {
    let home = Home::new("import-part-panics").expect("a home of the test");
    let (hub, through) = hub();
    let runs = Arc::new(Runs {
        through,
        told: Mutex::new(Vec::new()),
    });
    let writer: Arc<dyn Write> = Arc::clone(&runs) as Arc<dyn Write>;
    let clock: Arc<dyn Clock> = lock(&hub).clock();
    let (diagnostics, _queue) = Diagnostics::new();
    let mut import = Import::default();
    import
        .start(&parts::With {
            home: home.folder(),
            diagnostics: &diagnostics,
            writer: &writer,
            clock: &clock,
            port: PORT,
            log: &PanickingLog { hub: &hub },
            grace: WAIT,
        })
        .expect("the start of the daemon goes on");
    let bound = Bound::after(WAIT);
    while import.is_on() {
        assert!(
            !bound.passed(),
            "the thread of the importer ends by its panic"
        );
        pause(Duration::from_millis(5));
    }
    import.stop();
    assert_eq!(
        *runs.told.lock().unwrap_or_else(PoisonError::into_inner),
        [true, false],
        "it ran, and then it stopped: Importing in crates/hive/src/daemon/import.rs"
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

/// An importer whose home is another's, or gone, ends by itself. Before its first tick it reads no
/// transcript and makes no memory in the home at the path, and at its stop it writes no progress.
/// One whose home stays writes the progress at the end of the file as it stops.
#[test]
fn an_importer_whose_home_is_another_writes_nothing_there() {
    let recorded = recorded();
    // How often the importer finds its home before another is there, and the progresses in the log.
    for (looks, progresses) in [(0, 0), (1, 1), (2, 2)] {
        let (home, _) = listed("import-part-replaced", &recorded);
        let (hub, writer) = hub();
        let clock: Arc<dyn Clock> = lock(&hub).clock();
        let (diagnostics, queue) = Diagnostics::new();
        let looked = AtomicUsize::new(0);
        let stands: parts::Stands = Arc::new(move || looked.fetch_add(1, Ordering::SeqCst) < looks);
        let mut import = Import::default();
        import.home_stands(&stands);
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
        let requests = || {
            counted(&logged(&hub))
                .get(&(
                    "model_request.completed".to_owned(),
                    "transcript_import".to_owned(),
                ))
                .copied()
                .unwrap_or(0)
        };
        let bound = Bound::after(WAIT);
        // The first tick reads the transcript whole, up to the last of its seven requests.
        while (looks == 0 && import.is_on()) || (looks > 0 && requests() < 7) {
            assert!(!bound.passed(), "{looks} looks: {}", queue.taken());
            pause(Duration::from_millis(5));
        }
        import.stop();
        let events = logged(&hub);
        assert_eq!(progressed(&events).len(), progresses, "{looks} looks");
        let memory = home
            .folder()
            .join(folders::FOLDER)
            .join("claude-code.memory");
        assert_eq!(memory.exists(), looks > 0, "{looks} looks");
        assert_eq!(events.is_empty(), looks == 0, "{looks} looks");
    }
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

// The looks of the importer, and the end of a session whose transcript stays quiet (`quiet.rs`).

/// The start of the clock of the daemon of these tests: 2030-01-10, three days after the session of
/// the recorded transcript, so that its events are old.
const START: i64 = 1_894_262_400_000;

/// A hub over a store in memory whose clock is `clock`, and the writer of the parts through it.
fn hub_at(clock: &Arc<SimulatedClock>) -> (Arc<Mutex<Hub<MemoryStore>>>, Arc<dyn Write>) {
    let clock: Arc<dyn Clock> = Arc::clone(clock) as _;
    let hub = hub_with(13, move |mut parts, _| {
        parts.clock = clock;
        Hub::new(parts)
    })
    .hub;
    let hub = Arc::new(Mutex::new(hub));
    let writer: Arc<dyn Write> = Arc::new(Through(Arc::clone(&hub)));
    (hub, writer)
}

/// The time `minutes` after the start of the tests.
fn minute(minutes: u64) -> hive_core::time::Timestamp {
    let start = hive_core::time::Timestamp::from_unix_millis(START).expect("a time");
    let since = hive_core::time::Duration::from_millis(minutes * 60 * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

/// The tick of the ends of the quiet sessions, as the socket runs it: the ends that it wrote.
fn lose_quiet(hub: &Arc<Mutex<Hub<MemoryStore>>>) -> usize {
    let before = losses(hub).len();
    let waiting = lock(hub).lose_quiet();
    if let Some(waiting) = waiting {
        let kept = waiting.kept_now();
        lock(hub).lost_quiet(kept);
    }
    losses(hub).len() - before
}

/// The tick of the close of the runs, as the socket runs it.
fn close_runs(hub: &Arc<Mutex<Hub<MemoryStore>>>) {
    let waiting = lock(hub).close_runs();
    if let Some(waiting) = waiting {
        let kept = waiting.kept_now();
        lock(hub).closed(kept);
    }
}

/// The times of the ends `lost` in the log, in its order.
fn losses(hub: &Arc<Mutex<Hub<MemoryStore>>>) -> Vec<String> {
    logged(hub)
        .iter()
        .filter(|event| {
            event["kind"] == "session.ended" && event["data"]["cause"]["kind"] == "lost"
        })
        .map(|event| event["at"].as_str().expect("a time").to_owned())
        .collect()
}

/// The times of the closes of runs in the log, in its order.
fn closes(hub: &Arc<Mutex<Hub<MemoryStore>>>) -> Vec<String> {
    logged(hub)
        .iter()
        .filter(|event| event["kind"] == "run.ended")
        .map(|event| event["at"].as_str().expect("a time").to_owned())
        .collect()
}

/// The time of the last event of the import by which a session went on: the latest of those
/// that are no report.
fn last_of_import(hub: &Arc<Mutex<Hub<MemoryStore>>>) -> String {
    logged(hub)
        .iter()
        .filter(|event| event["source"] == "transcript_import")
        .filter(|event| {
            let kind = event["kind"].as_str().expect("a kind");
            !kind.ends_with(".reported") && kind != "session.started"
        })
        .filter_map(|event| event["at"].as_str().map(str::to_owned))
        .max()
        .expect("the import wrote events")
}

/// A line of the assistant like the last of `recorded`, as a later request at `at`.
fn later_line(recorded: &[u8], at: &str) -> Vec<u8> {
    let last = recorded
        .split(|&byte| byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .rfind(|line| line["type"] == "assistant" && line["requestId"].is_string())
        .expect("the transcript holds a request");
    let mut line = last;
    let again = |value: &Value| format!("{}2", value.as_str().expect("an id"));
    line["uuid"] = Value::from(again(&line["uuid"]));
    line["requestId"] = Value::from(again(&line["requestId"]));
    line["message"]["id"] = Value::from(again(&line["message"]["id"]));
    line["timestamp"] = Value::from(at);
    let mut bytes = serde_json::to_vec(&line).expect("a line");
    bytes.push(b'\n');
    bytes
}

/// A session that the import alone knows ends `lost` at the first whole look that finds its
/// transcript read to its end, where its last event lies an hour or more before the clock of the
/// daemon: not at the look that read it, once, at its last event, whatever the time of the tick,
/// and its run closes an hour after that end. A line that the import reads later takes the end
/// back, and the look that read it saw the transcript grow: the session ends again at that line
/// once a whole look found it read to its end and that look, later than the line, lies an hour
/// before the clock, and not a minute before.
#[test]
fn a_session_that_the_import_alone_knows_ends_lost_once_read_whole_an_hour_after_its_last_event() {
    /// Where the hour is counted.
    const QUIET: &str = "Quiet::due in crates/hive/src/daemon/quiet.rs";

    let recorded = recorded();
    let (home, path) = listed("import-quiet-end", &recorded);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, writer) = hub_at(&clock);
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let at = |minutes: u64, importer: &mut Importer, kept: &mut Keeper| {
        clock.set(minute(minutes));
        tick(importer, kept)
    };
    assert!(
        at(0, &mut importer, &mut kept).parts > 0,
        "the import reads the transcript"
    );
    let last = last_of_import(&hub);
    assert_eq!(lose_quiet(&hub), 0, "the look read on in it");
    at(1, &mut importer, &mut kept);
    assert_eq!(
        lose_quiet(&hub),
        1,
        "read whole, three days after its last event: {QUIET}"
    );
    assert_eq!(
        losses(&hub),
        std::slice::from_ref(&last),
        "lost at its last event, not at the tick"
    );
    at(2, &mut importer, &mut kept);
    assert_eq!(lose_quiet(&hub), 0, "once");
    close_runs(&hub);
    let lost_at: hive_core::time::Timestamp = last.parse().expect("a time");
    let hour = hive_core::time::Duration::from_millis(hive_store::ingest::CLOSE_AFTER_MS)
        .expect("an hour");
    let closed_at = lost_at.checked_add(hour).expect("a time").to_string();
    assert_eq!(
        closes(&hub),
        [closed_at],
        "the run closes an hour after the end"
    );

    // A later line of the transcript, written five minutes before the look that reads it, takes
    // the end back, and the session is quiet again an hour after the look that saw it grow, the
    // later of the two.
    let line_at = minute(5).to_string();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the transcript opens");
    std::io::Write::write_all(&mut file, &later_line(&recorded, &line_at)).expect("a line");
    drop(file);
    assert!(
        at(10, &mut importer, &mut kept).parts > 0,
        "the import reads the line"
    );
    assert_eq!(last_of_import(&hub), line_at);
    at(11, &mut importer, &mut kept);
    assert_eq!(lose_quiet(&hub), 0, "read whole, the line six minutes old");
    at(65, &mut importer, &mut kept);
    assert_eq!(
        lose_quiet(&hub),
        0,
        "an hour after the line, and 55 minutes after the look that read it: {QUIET}"
    );
    at(69, &mut importer, &mut kept);
    assert_eq!(lose_quiet(&hub), 0, "59 minutes after the look: {QUIET}");
    at(70, &mut importer, &mut kept);
    assert_eq!(
        lose_quiet(&hub),
        1,
        "an hour after the look that read the line: {QUIET}"
    );
    assert_eq!(losses(&hub), [last, line_at], "lost at the line");
}

/// The transcript `recorded` as the transcript of another session, its `n`th copy: the id of its
/// session and every other id of its lines changed, so that its events are other events, and the
/// id of its session.
fn copy_of(recorded: &[u8], n: u8) -> (Vec<u8>, String) {
    /// Changes every id in `value` for the copy `digit`: the first digit of an id in the form of a
    /// UUID, and the first character after the prefix of an id like `req_...`.
    fn change(value: &mut Value, digit: char) {
        match value {
            Value::String(text) => {
                let uuid = text.len() == 36
                    && text.char_indices().all(|(at, c)| match at {
                        8 | 13 | 18 | 23 => c == '-',
                        _ => c.is_ascii_hexdigit(),
                    });
                let prefixed = text.len() > 4
                    && text.as_bytes()[3] == b'_'
                    && text[..3].bytes().all(|byte| byte.is_ascii_lowercase());
                if uuid {
                    text.replace_range(..1, &digit.to_string());
                } else if prefixed {
                    text.replace_range(4..5, &digit.to_string());
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| change(item, digit)),
            Value::Object(fields) => fields.values_mut().for_each(|field| change(field, digit)),
            _ => {}
        }
    }

    let digit = char::from_digit(u32::from(n), 16).expect("a hexadecimal digit");
    let mut copy = Vec::new();
    for line in recorded.split(|&byte| byte == b'\n') {
        if line.is_empty() {
            continue;
        }
        let mut value: Value = serde_json::from_slice(line).expect("a line is JSON");
        change(&mut value, digit);
        copy.extend(serde_json::to_vec(&value).expect("a line"));
        copy.push(b'\n');
    }
    let session = session_of(&copy);
    (copy, session)
}

/// A restart over a home of old transcripts, each read to its end before it and each session's
/// last event within the hour then: the first whole look after the restart finds each read to its
/// end, and their last events now days old, so the tick after it ends each `lost`, once, at its
/// last event, and does not wait an hour after the start of the daemon.
#[test]
fn a_restart_over_old_transcripts_read_whole_ends_them_at_the_first_whole_look() {
    let recorded = recorded();
    let home = Home::new("import-restart-quiet").expect("a home of the test");
    let projects = home.folder().join("projects");
    let copies: Vec<(Vec<u8>, String)> = (1..=3).map(|n| copy_of(&recorded, n)).collect();
    for (copy, session) in &copies {
        let path = projects.join("p-one").join(format!("{session}.jsonl"));
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&path, copy).expect("the transcript is written");
    }
    assert!(folders::add(home.folder(), "claude-code", &projects).expect("the list is written"));
    // The daemon ran ten minutes after the last line of the transcripts.
    let ran: hive_core::time::Timestamp = "2030-01-07T08:10:00.000Z".parse().expect("a time");
    let clock = Arc::new(SimulatedClock::new(ran));
    let (hub, writer) = hub_at(&clock);
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert!(tick(&mut importer, &mut kept).parts > 0, "the import reads");
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "read to their end");
    assert_eq!(
        lose_quiet(&hub),
        0,
        "read whole, their last events ten minutes old"
    );
    let lasts: BTreeMap<String, String> = logged(&hub)
        .iter()
        .filter(|event| event["source"] == "transcript_import")
        .filter(|event| {
            let kind = event["kind"].as_str().expect("a kind");
            !kind.ends_with(".reported") && kind != "session.started"
        })
        .filter_map(|event| {
            let session = event["session"].as_str()?.to_owned();
            Some((session, event["at"].as_str().expect("a time").to_owned()))
        })
        .fold(BTreeMap::new(), |mut lasts, (session, at)| {
            let last = lasts.entry(session).or_insert_with(|| at.clone());
            *last = (*last).clone().max(at);
            lasts
        });
    assert_eq!(lasts.len(), 3, "three sessions");

    // The restart, three days later: the importer stops and writes the progress that waits, the
    // memory of the looks goes, and the importer starts again from the log.
    importer.stop(&mut kept);
    *lock(&hub).quiet() = crate::daemon::quiet::Quiet::default();
    clock.set(minute(0));
    let mut again = keeper(&hub, &writer);
    let mut restarted =
        Importer::claude_code(home.folder(), &mut again).expect("the importer starts again");
    assert_eq!(
        tick(&mut restarted, &mut again).parts,
        0,
        "nothing more to read"
    );
    assert_eq!(
        lose_quiet(&hub),
        3,
        "at the first whole look after the restart: the found sessions of the look in crates/hive/src/daemon/import.rs, and Quiet::take in crates/hive/src/daemon/quiet.rs"
    );
    let mut lost: Vec<(String, String)> = logged(&hub)
        .iter()
        .filter(|event| {
            event["kind"] == "session.ended" && event["data"]["cause"]["kind"] == "lost"
        })
        .map(|event| {
            (
                event["session"].as_str().expect("a session").to_owned(),
                event["at"].as_str().expect("a time").to_owned(),
            )
        })
        .collect();
    lost.sort();
    assert_eq!(
        lost,
        lasts.into_iter().collect::<Vec<_>>(),
        "each at its last event"
    );
    clock.set(minute(1));
    tick(&mut restarted, &mut again);
    assert_eq!(lose_quiet(&hub), 0, "once each");
}

/// A folder put on the list while the daemon runs, of transcripts whose last events lie three days
/// back: the look that first reads them saw no growth, as the first look after a restart, so the
/// first whole look after it ends each `lost`, once, at its last event, and does not wait an hour
/// after the look that read them.
#[test]
fn a_folder_put_on_the_list_while_the_daemon_runs_ends_its_old_sessions_at_its_first_whole_look() {
    let recorded = recorded();
    let home = Home::new("import-listed-later").expect("a home of the test");
    let projects = home.folder().join("projects");
    std::fs::create_dir_all(&projects).expect("the folder is made");
    assert!(folders::add(home.folder(), "claude-code", &projects).expect("the list is written"));
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, writer) = hub_at(&clock);
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "an empty folder");
    assert_eq!(lose_quiet(&hub), 0);
    // Five minutes later, a folder of three old transcripts is put on the list.
    let later = home.folder().join("later");
    let copies: Vec<(Vec<u8>, String)> = (1..=3).map(|n| copy_of(&recorded, n)).collect();
    for (copy, session) in &copies {
        let path = later.join("p-two").join(format!("{session}.jsonl"));
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
        std::fs::write(&path, copy).expect("the transcript is written");
    }
    assert!(folders::add(home.folder(), "claude-code", &later).expect("the list is written"));
    clock.set(minute(5));
    assert!(
        tick(&mut importer, &mut kept).parts > 0,
        "the import reads them"
    );
    assert_eq!(lose_quiet(&hub), 0, "the look read on in them");
    clock.set(minute(6));
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "read to their end");
    assert_eq!(
        lose_quiet(&hub),
        3,
        "at the first whole look after the look that first read them: Quiet::take in crates/hive/src/daemon/quiet.rs"
    );
    let lasts: BTreeMap<String, String> = logged(&hub)
        .iter()
        .filter(|event| event["source"] == "transcript_import")
        .filter(|event| {
            let kind = event["kind"].as_str().expect("a kind");
            !kind.ends_with(".reported") && kind != "session.started"
        })
        .filter_map(|event| {
            let session = event["session"].as_str()?.to_owned();
            Some((session, event["at"].as_str().expect("a time").to_owned()))
        })
        .fold(BTreeMap::new(), |mut lasts, (session, at)| {
            let last = lasts.entry(session).or_insert_with(|| at.clone());
            *last = (*last).clone().max(at);
            lasts
        });
    assert_eq!(lasts.len(), 3, "three sessions");
    let mut lost: Vec<(String, String)> = logged(&hub)
        .iter()
        .filter(|event| {
            event["kind"] == "session.ended" && event["data"]["cause"]["kind"] == "lost"
        })
        .map(|event| {
            (
                event["session"].as_str().expect("a session").to_owned(),
                event["at"].as_str().expect("a time").to_owned(),
            )
        })
        .collect();
    lost.sort();
    assert_eq!(
        lost,
        lasts.into_iter().collect::<Vec<_>>(),
        "each at its last event"
    );
    clock.set(minute(7));
    tick(&mut importer, &mut kept);
    assert_eq!(lose_quiet(&hub), 0, "once each");
}

/// A transcript longer than one tick reads stands in the middle of its file after that tick, and
/// its session is never quiet there, however old its last event: the tick after the one that
/// read on in it ends it not while it reads on. The look after the first that read on in it saw
/// it grow, so once a whole look reads nothing more of it, the session is quiet an hour after the
/// end of that look, and not a minute before, and ends at its last event.
#[test]
fn a_transcript_still_mid_file_is_never_quiet() {
    use crate::import::follow::PART_LINES_MOST;
    use crate::import::importer::PARTS_MOST;

    let recorded = recorded();
    let session = session_of(&recorded);
    // More lines than one tick reads, after the recorded ones: lines of the mode of the session,
    // from which the adapter writes no event.
    let mut long = recorded.clone();
    let filler = format!(r#"{{"type":"mode","mode":"normal","sessionId":"{session}"}}"#);
    for _ in 0..(PARTS_MOST * PART_LINES_MOST + 900) {
        long.extend_from_slice(filler.as_bytes());
        long.push(b'\n');
    }
    let (home, _) = listed("import-mid-file", &long);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, writer) = hub_at(&clock);
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let length = u64::try_from(long.len()).expect("a length");
    let read = |importer: &Importer| {
        importer
            .progressed()
            .0
            .get(&session)
            .map_or(0, |progress| progress.followed.read)
    };
    assert_eq!(
        tick(&mut importer, &mut kept).parts,
        u64::try_from(PARTS_MOST).expect("a count"),
        "a tick reads its most parts of one file"
    );
    assert!(read(&importer) < length, "the import stands mid-file");
    assert_eq!(
        lose_quiet(&hub),
        0,
        "mid-file, three days after its last event: Quiet::take in crates/hive/src/daemon/quiet.rs"
    );
    clock.set(minute(1));
    assert!(tick(&mut importer, &mut kept).parts > 0, "it reads on");
    assert_eq!(read(&importer), length, "to the end of the file");
    assert_eq!(lose_quiet(&hub), 0, "the look read on in it");
    clock.set(minute(2));
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "nothing more");
    assert_eq!(
        lose_quiet(&hub),
        0,
        "read whole, a minute after the look that saw it grow: Quiet::due in crates/hive/src/daemon/quiet.rs"
    );
    clock.set(minute(60));
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "nothing more");
    assert_eq!(lose_quiet(&hub), 0, "59 minutes after that look");
    clock.set(minute(61));
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "nothing more");
    assert_eq!(lose_quiet(&hub), 1, "an hour after it");
    assert_eq!(losses(&hub), [last_of_import(&hub)], "at its last event");
}

/// A transcript that grows only with lines from which the adapter writes no event, as attachments
/// and lines of the system, of the queue and of the mode, is read whole between the looks that read
/// on in it, three days after its last event: it never ends while it grows, for an hour and a half,
/// as each look after the first that reads on in it saw it grow. Once it stops growing, it ends an
/// hour after the end of the last look that saw it grow, and not a minute before, at its last
/// event.
#[test]
fn a_transcript_that_grows_with_no_event_never_ends_while_it_grows() {
    /// Where the hour is counted.
    const QUIET: &str = "Quiet::due in crates/hive/src/daemon/quiet.rs";

    let recorded = recorded();
    let session = session_of(&recorded);
    let (home, path) = listed("import-grows-no-event", &recorded);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, writer) = hub_at(&clock);
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert!(tick(&mut importer, &mut kept).parts > 0, "the import reads");
    let last = last_of_import(&hub);
    let half_a_minute = hive_core::time::Duration::from_millis(30_000).expect("a duration");
    for at in 1..=90 {
        let now = minute(at);
        let stamp = now.to_string();
        let line = match at % 4 {
            0 => json!({
                "type": "attachment",
                "attachment": {"type": "date"},
                "sessionId": session,
                "timestamp": stamp,
            }),
            1 => json!({
                "type": "system",
                "subtype": "turn_duration",
                "durationMs": 5,
                "sessionId": session,
                "timestamp": stamp,
            }),
            2 => json!({
                "type": "queue-operation",
                "operation": "enqueue",
                "sessionId": session,
                "timestamp": stamp,
            }),
            _ => json!({"type": "mode", "mode": "normal", "sessionId": session}),
        };
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("the transcript opens");
        let mut bytes = serde_json::to_vec(&line).expect("a line");
        bytes.push(b'\n');
        std::io::Write::write_all(&mut file, &bytes).expect("a line");
        drop(file);
        clock.set(now);
        assert!(
            tick(&mut importer, &mut kept).parts > 0,
            "minute {at}: the import reads the line"
        );
        assert_eq!(lose_quiet(&hub), 0, "minute {at}: the look read on in it");
        // Half a minute later, a whole look reads it to its end.
        clock.set(now.checked_add(half_a_minute).expect("a time"));
        assert_eq!(
            tick(&mut importer, &mut kept).parts,
            0,
            "minute {at}: nothing more"
        );
        assert_eq!(
            lose_quiet(&hub),
            0,
            "minute {at}: read whole, half a minute after a look saw it grow: {QUIET}"
        );
    }
    assert_eq!(last_of_import(&hub), last, "the lines gave no event");
    assert!(losses(&hub).is_empty(), "never ended while it grew");
    // The last look that saw it grow ended at minute 90.
    clock.set(minute(149));
    tick(&mut importer, &mut kept);
    assert_eq!(lose_quiet(&hub), 0, "59 minutes after it: {QUIET}");
    clock.set(minute(150));
    tick(&mut importer, &mut kept);
    assert_eq!(lose_quiet(&hub), 1, "an hour after it");
    assert_eq!(losses(&hub), [last], "at its last event");
}

/// The writer of a hub that, once armed, runs the tick of the ends of the quiet sessions between
/// the keep of the next input that a part hands and the catch-up of the hub to it: as where the
/// writer runs the job of a part before the job of that tick, which the hub handed from
/// projections that did not yet reflect the part.
struct Landing {
    /// The hub.
    hub: Arc<Mutex<Hub<MemoryStore>>>,
    /// The writer through the hub, for the rest.
    through: Arc<dyn Write>,
    /// Whether the tick runs at the next input.
    armed: AtomicBool,
    /// Whether that tick handed a job to the writer, and the ends that it wrote.
    ticked: Mutex<Option<(bool, usize)>>,
}

impl Write for Landing {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        let reading = lock(&self.hub).doors().read(&handing.bytes);
        let (waiting, gave) = lock(&self.hub).hand(handing, reading)?;
        let kept = waiting.kept_now();
        if self.armed.swap(false, Ordering::SeqCst) {
            let before = losses(&self.hub).len();
            let waiting = lock(&self.hub).lose_quiet();
            let handed = waiting.is_some();
            if let Some(waiting) = waiting {
                let kept = waiting.kept_now();
                lock(&self.hub).lost_quiet(kept);
            }
            let ended = losses(&self.hub).len() - before;
            *self.ticked.lock().unwrap_or_else(PoisonError::into_inner) = Some((handed, ended));
        }
        lock(&self.hub).written(kept)?;
        let observed = gave.lock().unwrap_or_else(PoisonError::into_inner).take();
        observed.ok_or(NotWritten::Lost)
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

/// A line of the transcript that the writer keeps after the hub found its session quiet, and
/// before the job of the tick of the ends, keeps the session: the hub found it read whole and its
/// last event three days old by its projections, which did not yet reflect the line, and handed
/// the job, and the tree of the writer holds the line, a later sign of life than the hub saw, so
/// the job ends nothing.
#[test]
fn a_line_kept_before_the_job_of_the_quiet_ends_keeps_its_session() {
    let recorded = recorded();
    let (home, path) = listed("import-quiet-landing", &recorded);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, through) = hub_at(&clock);
    let landing = Arc::new(Landing {
        hub: Arc::clone(&hub),
        through,
        armed: AtomicBool::new(false),
        ticked: Mutex::new(None),
    });
    let writer: Arc<dyn Write> = Arc::clone(&landing) as Arc<dyn Write>;
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert!(tick(&mut importer, &mut kept).parts > 0, "the import reads");
    clock.set(minute(1));
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "read to its end");
    // A line of the session now, which the next tick reads and hands while the tick of the ends
    // runs between its keep and the catch-up of the hub.
    let line_at = minute(2).to_string();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the transcript opens");
    std::io::Write::write_all(&mut file, &later_line(&recorded, &line_at)).expect("a line");
    drop(file);
    clock.set(minute(2));
    landing.armed.store(true, Ordering::SeqCst);
    assert!(
        tick(&mut importer, &mut kept).parts > 0,
        "the import reads the line"
    );
    assert_eq!(
        *landing
            .ticked
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        Some((true, 0)),
        "the hub handed the job, which ended nothing: Hub::lose_quiet in crates/hive/src/daemon/hub.rs"
    );
    assert_eq!(last_of_import(&hub), line_at, "the line is kept");
    assert_eq!(lose_quiet(&hub), 0, "the look read on in it");
    assert!(losses(&hub).is_empty(), "the session never ended");
}

/// The same where the session was quiet by the looks: the running daemon saw its transcript grow,
/// with a line at minute 1, and a whole look began an hour after that; a line lands on the writer
/// five seconds after that look, between the hub's look and the job of the tick of the ends. The
/// job holds each end to the last sign of life that the hub saw, whatever made the session quiet,
/// and ends nothing.
#[test]
fn a_line_kept_before_the_job_keeps_a_session_quiet_by_the_looks() {
    use crate::daemon::quiet::Since;

    let recorded = recorded();
    let (home, path) = listed("import-quiet-landing-looks", &recorded);
    let clock = Arc::new(SimulatedClock::new(minute(0)));
    let (hub, through) = hub_at(&clock);
    let landing = Arc::new(Landing {
        hub: Arc::clone(&hub),
        through,
        armed: AtomicBool::new(false),
        ticked: Mutex::new(None),
    });
    let writer: Arc<dyn Write> = Arc::clone(&landing) as Arc<dyn Write>;
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    assert!(tick(&mut importer, &mut kept).parts > 0, "the import reads");
    let append = |bytes: &[u8]| {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("the transcript opens");
        std::io::Write::write_all(&mut file, bytes).expect("a line");
    };
    let first_line = later_line(&recorded, &minute(1).to_string());
    append(&first_line);
    clock.set(minute(1));
    assert!(
        tick(&mut importer, &mut kept).parts > 0,
        "the import reads the line"
    );
    clock.set(minute(2));
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "nothing more");
    assert_eq!(lose_quiet(&hub), 0, "a minute after the line");
    let seconds =
        |count: u64| hive_core::time::Duration::from_millis(count * 1000).expect("a duration");
    // A whole look ten seconds after the hour from the look that read the line.
    let looked = minute(61).checked_add(seconds(10)).expect("a time");
    clock.set(looked);
    assert_eq!(tick(&mut importer, &mut kept).parts, 0, "nothing more");
    let since: Vec<Since> = lock(&hub)
        .quiet()
        .due(looked, |_, _| None)
        .into_iter()
        .map(|due| due.since)
        .collect();
    assert_eq!(since, [Since::Looks], "quiet by the looks");
    // Five seconds later, a line lands while the tick of the ends runs.
    let mut grown = recorded.clone();
    grown.extend_from_slice(&first_line);
    let now = minute(61).checked_add(seconds(15)).expect("a time");
    let line_at = now.to_string();
    append(&later_line(&grown, &line_at));
    clock.set(now);
    landing.armed.store(true, Ordering::SeqCst);
    assert!(
        tick(&mut importer, &mut kept).parts > 0,
        "the import reads the new line"
    );
    assert_eq!(
        *landing
            .ticked
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        Some((true, 0)),
        "the hub handed the job, which ended nothing: Hub::lose_quiet in crates/hive/src/daemon/hub.rs"
    );
    assert_eq!(last_of_import(&hub), line_at, "the line is kept");
    assert_eq!(lose_quiet(&hub), 0, "the look read on in it");
    assert!(losses(&hub).is_empty(), "the session never ended");
}

/// The writer of a hub that keeps the looks that it is told.
struct Looks {
    /// The writer through the hub.
    through: Arc<dyn Write>,
    /// The looks, in their order.
    looks: Mutex<Vec<Look>>,
}

impl Write for Looks {
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        self.through.write(job)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        self.through.hand(handing)
    }

    fn ask_shadow(&self) {
        self.through.ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.through.flight()
    }

    fn looked(&self, look: Look) {
        self.looks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(look.clone());
        self.through.looked(look);
    }
}

/// What the looks of the importer tell: the sessions that a tick read on in, or that it knew for
/// the first time, and whether the keeper refused none of its parts. A tick whose part the keeper
/// refused, as at a stop, is no whole look.
#[test]
fn a_look_names_the_sessions_that_it_read_on_in_and_whether_it_was_whole() {
    let recorded = recorded();
    let session = session_of(&recorded);
    let (home, path) = listed("import-looks", &recorded);
    let (hub, through) = hub();
    let looks = Arc::new(Looks {
        through,
        looks: Mutex::new(Vec::new()),
    });
    let writer: Arc<dyn Write> = Arc::clone(&looks) as Arc<dyn Write>;
    let mut kept = keeper(&hub, &writer);
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let look = |importer: &mut Importer, kept: &mut Keeper| {
        tick(importer, kept);
        let told = looks.looks.lock().unwrap_or_else(PoisonError::into_inner);
        let look = told.last().expect("a tick tells its look").clone();
        assert_eq!(look.is_cut, kept.refused, "a part was refused");
        (look.grown.into_iter().collect::<Vec<_>>(), look.whole)
    };
    assert_eq!(
        look(&mut importer, &mut kept),
        (vec![session.clone()], true),
        "the first read"
    );
    assert_eq!(
        look(&mut importer, &mut kept),
        (Vec::new(), true),
        "nothing more to read"
    );
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .expect("the transcript opens");
    std::io::Write::write_all(
        &mut file,
        &later_line(&recorded, "2030-01-07T09:30:00.000Z"),
    )
    .expect("a line");
    drop(file);
    kept.stopping.store(true, Ordering::SeqCst);
    assert_eq!(
        look(&mut importer, &mut kept),
        (Vec::new(), false),
        "a refused part"
    );
    kept.stopping.store(false, Ordering::SeqCst);
    assert_eq!(
        look(&mut importer, &mut kept),
        (vec![session], true),
        "the line is read"
    );
}

/// A look is whole only where the list of folders read and each listed folder that is there opens
/// and lists, at each tick for as long as one does not, though the importer says the trouble once:
/// a listed path that is no folder, and a list that does not read, keep every look from being
/// whole, and a listed folder that is not there does not.
#[test]
fn a_look_is_whole_only_where_the_list_and_each_listed_folder_read() {
    let recorded = recorded();
    let (home, _) = listed("import-whole", &recorded);
    let (hub, through) = hub();
    let looks = Arc::new(Looks {
        through,
        looks: Mutex::new(Vec::new()),
    });
    let writer: Arc<dyn Write> = Arc::clone(&looks) as Arc<dyn Write>;
    let mut kept = keeper(&hub, &writer);
    kept.home = home.folder().to_owned();
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let whole = |importer: &mut Importer, kept: &mut Keeper| {
        let ticked = tick(importer, kept);
        let told = looks.looks.lock().unwrap_or_else(PoisonError::into_inner);
        let look = told.last().expect("a tick tells its look");
        assert!(!look.is_cut, "it came to every transcript");
        (look.whole, ticked.said.len())
    };
    assert_eq!(whole(&mut importer, &mut kept), (true, 0), "the first read");
    // A listed path that is a file and no folder.
    let not_a_folder = home.folder().join("not-a-folder");
    std::fs::write(&not_a_folder, "invented").expect("written");
    assert!(folders::add(home.folder(), "claude-code", &not_a_folder).expect("listed"));
    assert_eq!(
        whole(&mut importer, &mut kept),
        (false, 1),
        "said, and not whole"
    );
    assert_eq!(
        whole(&mut importer, &mut kept),
        (false, 0),
        "said no more, and still not whole"
    );
    std::fs::remove_file(&not_a_folder).expect("removed");
    assert!(
        whole(&mut importer, &mut kept).0,
        "a listed folder that is not there"
    );
    // A list that does not read.
    let list = folders::list_file(home.folder(), "claude-code");
    let text = std::fs::read(&list).expect("the list reads");
    std::fs::write(&list, [0xff, 0xfe, b'\n']).expect("written");
    assert_eq!(
        whole(&mut importer, &mut kept),
        (false, 1),
        "said, and not whole"
    );
    assert_eq!(
        whole(&mut importer, &mut kept),
        (false, 0),
        "said no more, and still not whole"
    );
    std::fs::write(&list, text).expect("written");
    assert_eq!(whole(&mut importer, &mut kept), (true, 0), "the list reads");
}

/// The users of the test of the kept looks: the user whose private group is `gid`, folders with no
/// ACL on a file system that keeps them, and a count of the looks over the accounts, which find no
/// other account of the group.
#[cfg(target_os = "linux")]
struct Counted {
    user: u32,
    gid: u32,
    looks: Arc<std::sync::atomic::AtomicU64>,
}

#[cfg(target_os = "linux")]
impl folders::Users for Counted {
    fn effective(&self) -> u32 {
        self.user
    }

    fn user(&self, uid: u32) -> Option<(String, u32)> {
        (uid == self.user).then(|| ("dana".to_owned(), self.gid))
    }

    fn group(&self, gid: u32) -> Option<(String, Vec<String>)> {
        (gid == self.gid).then(|| ("dana".to_owned(), Vec::new()))
    }

    fn file_system(&self, _place: folders::Place<'_>) -> Option<i64> {
        folders::keeping_acls().first().copied()
    }

    fn access_acl(&self, _place: folders::Place<'_>) -> Option<bool> {
        Some(false)
    }

    fn another_has_primary(&self, gid: u32, user: u32) -> Option<bool> {
        assert_eq!((gid, user), (self.gid, self.user));
        self.looks.fetch_add(1, Ordering::Relaxed);
        Some(false)
    }
}

/// The part keeps the answers of the looks over the accounts that its judgement of the listed
/// folders makes for the ticks of a minute, as the importer keeps its own: a listed folder that the
/// user's private group may write makes one look on the first tick, the other ticks of the minute
/// make none, and the first tick after it looks again.
#[cfg(target_os = "linux")]
#[test]
fn the_part_looks_over_the_accounts_once_a_minute() {
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};

    let recorded = recorded();
    let (home, _) = listed("import-part-looks", &recorded);
    let projects = home.folder().join("projects");
    std::fs::set_permissions(&projects, std::fs::Permissions::from_mode(0o775))
        .expect("the mode is set");
    let metadata = std::fs::metadata(&projects).expect("the folder reads");
    let (hub, writer) = hub();
    let mut kept = keeper(&hub, &writer);
    kept.home = home.folder().to_owned();
    let looked = Arc::new(std::sync::atomic::AtomicU64::new(0));
    kept.looks = folders::Looks::of(Box::new(Counted {
        user: metadata.uid(),
        gid: metadata.gid(),
        looks: Arc::clone(&looked),
    }));
    let mut importer =
        Importer::claude_code(home.folder(), &mut kept).expect("the importer starts");
    let looks = || looked.load(Ordering::Relaxed);
    tick(&mut importer, &mut kept);
    assert_eq!(looks(), 1, "the first tick looks");
    for _ in 1..importer::PROGRESS_TICKS {
        tick(&mut importer, &mut kept);
    }
    assert_eq!(looks(), 1, "the other ticks of the minute make no look");
    tick(&mut importer, &mut kept);
    assert_eq!(looks(), 2, "the first tick after the minute looks again");
}

/// The sessions whose transcripts moved: by the bytes read and by the scan of a long line, a
/// transcript of a worker counted for its session, and every transcript the first time.
#[test]
fn the_sessions_grown_are_those_whose_transcripts_moved() {
    use crate::import::follow::{Followed, Head, Scan};
    use crate::import::progress::{Progress, Progressed};

    let at = |read: u64, scanned: Option<u64>| Progress {
        followed: Followed {
            read,
            head: None,
            scanned: scanned.map(|to| Scan {
                to,
                first: Head("00".repeat(8)),
            }),
        },
        ..Progress::default()
    };
    let mut known = BTreeMap::new();
    let mut progressed = Progressed::default();
    progressed.0.insert("one".to_owned(), at(10, None));
    progressed.0.insert("two".to_owned(), at(10, None));
    progressed.0.insert("two.worker".to_owned(), at(10, None));
    let names = |grown: BTreeSet<String>| grown.into_iter().collect::<Vec<_>>();
    assert_eq!(
        names(grown(&mut known, &progressed)),
        ["one", "two"],
        "known first"
    );
    assert!(grown(&mut known, &progressed).is_empty(), "nothing moved");
    progressed.0.insert("two.worker".to_owned(), at(20, None));
    assert_eq!(
        names(grown(&mut known, &progressed)),
        ["two"],
        "its worker read on"
    );
    progressed.0.insert("one".to_owned(), at(10, Some(64)));
    assert_eq!(
        names(grown(&mut known, &progressed)),
        ["one"],
        "a long line scanned on"
    );
    progressed.0.insert("one".to_owned(), at(0, None));
    assert_eq!(
        names(grown(&mut known, &progressed)),
        ["one"],
        "read again from its start"
    );
}

/// The sessions found first: those of the transcripts whose progress the part did not know yet, a
/// transcript of a worker counted for its session, and each once.
#[test]
fn the_sessions_found_first_are_those_whose_transcripts_the_part_did_not_know() {
    use crate::import::progress::{Progress, Progressed};

    let mut known = BTreeMap::new();
    let mut progressed = Progressed::default();
    progressed.0.insert("one".to_owned(), Progress::default());
    progressed
        .0
        .insert("two.worker".to_owned(), Progress::default());
    let names = |found: BTreeSet<String>| found.into_iter().collect::<Vec<_>>();
    assert_eq!(names(known_first(&mut known, &progressed)), ["one", "two"]);
    assert!(
        grown(&mut known, &progressed).is_empty(),
        "known, and nothing moved"
    );
    assert!(known_first(&mut known, &progressed).is_empty(), "once");
    progressed.0.insert("three".to_owned(), Progress::default());
    assert_eq!(names(known_first(&mut known, &progressed)), ["three"]);
}

/// A look hands the records of the live processes of this node in each profile whose folder of
/// projects is on the list, and passes over a record of a process of another machine that shares
/// the folder, which says nothing of the processes of this one. On Linux and macOS, where the form
/// of the time of the start of a process is known from no recording, the records are skipped and
/// counted, and none is handed.
#[test]
fn a_look_hands_the_records_of_the_processes_of_this_node_alone() {
    use hive_claude::sessions::{self, SYSTEM};

    let home = Home::new("records").expect("a home of the test");
    let projects = home.folder().join("projects");
    std::fs::create_dir_all(&projects).expect("the folder is made");
    assert!(folders::add(home.folder(), "claude-code", &projects).expect("the list is written"));
    let records = home.folder().join(sessions::FOLDER);
    std::fs::create_dir_all(&records).expect("the folder is made");
    let record = |pid: u32, machine: &str| {
        format!(
            r#"{{"pid":{pid},"sessionId":"s-{pid}","procStart":"134100000000000007","pidDomain":"{SYSTEM}:{machine}","version":"2.1.353","updatedAt":1893456000000}}"#
        )
    };
    std::fs::write(records.join("41.json"), record(41, "Sample-Node")).expect("written");
    std::fs::write(records.join("42.json"), record(42, "other-node")).expect("written");
    std::fs::write(records.join("41.key"), "invented").expect("written");
    let listed = |home: &Path| folders::listed(home, "claude-code").expect("the list reads");
    let read = super::records(&listed(home.folder()), &["sample-node".to_owned()]);
    assert_eq!(read.unread, 0);
    if sessions::PROC_START_KNOWN {
        let pids: Vec<u32> = read.records.iter().map(|record| record.pid).collect();
        assert_eq!(pids, [41], "the record of the other machine is passed over");
        assert!(read.skipped.is_empty(), "{:?}", read.skipped);
        assert_eq!(read.elsewhere, 1, "and counted");
    } else {
        assert_eq!(read.records, []);
        assert_eq!(
            read.skipped.values().sum::<u64>() + read.elsewhere,
            2,
            "skipped and counted"
        );
    }
    assert_eq!(
        super::records(
            &listed(&home.folder().join("no-home")),
            &["sample-node".to_owned()]
        ),
        sessions::Read::default(),
        "a home with no list"
    );
}
