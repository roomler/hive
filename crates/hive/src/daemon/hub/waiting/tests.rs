//! The lines of a transcript whose folder gives no answer, on the hub over a disk that the test plays.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};

use hive_adapter::{HarnessVersion, Tree};
use hive_api::server::Answer;
use hive_core::body::BodyRef;
use hive_core::event::Source;
use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::name::RunName;
use hive_core::place::Spelling;
use hive_core::time::Timestamp;
use hive_store::contract::{
    Appended, BlobError, Blobs, Claim, MemoryReader, MemoryStore, Passed, Reader, Store, StoreId,
    Writer,
};
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::places::Resolve as _;
use serde_json::{Value, json};

use super::*;
use crate::daemon::hub::testing::{Hubbed, hub_over, hub_with};
use crate::daemon::hub::{Hub, NotWritten, Parts, Took, on_what_is_known};
use crate::daemon::keep::{Busy, InMemory, Keeper};
use crate::daemon::picture::tests::{Case, Does};
use crate::daemon::picture::{AGAIN, LATELY, MISSES, NotRead, Reported};
use crate::daemon::quiet::Look;
use crate::daemon::ruled::Launches;
use crate::daemon::served::Handing;
use crate::daemon::stamp::{SEED_BYTES, STAMP, Stamp};

/// Where the rules are stated.
const RULES: &str = "the module doc of crates/hive/src/daemon/hub/waiting.rs";

const HARNESS: &str = "claude-code";

/// The folder that gives no answer, and one beside it that does.
const AWAY: &str = "/work/shop";
const HERE: &str = "/srv/till";

/// A drive that may go, a folder on it, and a link of the person to that folder.
const DRIVE: &str = "/Volumes/Kept";
const KEPT: &str = "/Volumes/Kept/shop";
const NEAR: &str = "/work/near";

/// The time of the hub of the test.
const START: i64 = 1_893_484_800_000;

/// A daemon of the test: its hub and its disk.
struct Node {
    hub: Hubbed,
    case: Case,
}

impl Node {
    /// One whose folder does as `does` says from the start.
    fn new(does: Option<Does>) -> Self {
        let case = Case::with([AWAY, HERE]);
        case.disk.turns(AWAY, does);
        Self::of(case)
    }

    /// One with a folder on [`DRIVE`] and a link to it.
    fn with_a_drive() -> Self {
        let case = Case::with([HERE, KEPT]);
        case.disk.leads(NEAR, KEPT);
        Self::of(case)
    }

    /// The drive hangs from now on, and so many of its folders are asked for that nobody asks below it any more.
    fn loses_its_drive(&self) {
        self.loses_so_much(2 * MISSES + 1);
    }

    /// The drive hangs from now on, and so many of its folders are asked for.
    fn loses_so_much(&self, folders: usize) {
        self.case.disk.turns(DRIVE, Some(Does::Hangs));
        for n in 0..folders {
            let other = Folder::new(format!("{DRIVE}/other{n}")).expect("a folder");
            let other = Reported::by_a_hook(other);
            self.case.picture.look_at(&other, LATELY);
        }
    }

    fn of(case: Case) -> Self {
        let mut hub = hub_with(3, |parts: Parts<_>, _| Hub::new(parts));
        hub.hub.go_by(&case.picture);
        Self { hub, case }
    }

    /// Does what a pass of the drain does for the folders of what was left.
    fn asks_again(&self) {
        let leaving = self.hub.hub.leaving().expect("the hub has a picture");
        leaving.asks_again();
    }

    /// Whether the passes of the drain go on asking for `folder`.
    fn goes_on_asking_for(&self, folder: &str) -> bool {
        // A pass reads anew what the one before was asked.
        let asked = [(); 3].map(|()| {
            self.case.was_asked(folder);
            self.asks_again();
            self.case.is_at_rest();
            self.case.was_asked(folder)
        });
        asked[2]
    }

    /// Posts a hook of the session as its shim does, `n` seconds after the start.
    fn posts(&mut self, n: i64, body: &Value) -> Answer {
        let stamp = stamp(n).text();
        self.asks(&format!("/hooks/{HARNESS}"), &[(STAMP, &stamp)], body)
    }

    fn asks(&mut self, path: &str, headers: &[(&str, &str)], body: &Value) -> Answer {
        let token = self.hub.token.clone();
        let body = body.to_string();
        let answer = self.hub.ask("POST", path, &token, headers, body.as_bytes());
        // What a reader brings stands before the next one comes.
        self.case.is_at_rest();
        answer
    }

    /// The folder answers from now on, and the drain asks for it until that is known.
    fn is_back(&self) {
        self.case.disk.turns(AWAY, None);
        // Before the clock goes on: whoever is read then took too long, and is asked again only later.
        self.case.is_at_rest();
        self.case.passes_by(AGAIN);
        self.knows(AWAY);
    }

    /// Asks for `folder` as the drain does, once in each pass, until it is known.
    fn knows(&self, folder: &str) {
        let folder = Reported::by_a_hook(Folder::new(folder).expect("a folder"));
        for _ in 0..3 {
            if self.case.picture.reported(&folder).is_ok() {
                return;
            }
            self.case.picture.asks_again();
            self.case.is_at_rest();
        }
        panic!("the folder answers, and nobody knows it: {RULES}");
    }

    /// The texts of the log, in an order that says nothing of when each came.
    fn log(&self) -> Vec<String> {
        let mut texts = self.hub.texts();
        texts.sort();
        texts
    }

    /// Hands a line of the transcript of [`SESSION`] in [`AWAY`] as the importer does, and says whether it was taken.
    fn imports(&mut self) -> bool {
        self.imports_lines(format!("{}\n", Self::line_in(AWAY)).as_bytes())
    }

    /// A line of the transcript of the session in `folder`.
    fn line_in(folder: &str) -> Value {
        Self::line_of(SESSION, folder)
    }

    /// A line of `session` in `folder`. A transcript may hold lines of several sessions, each of which has one folder.
    fn line_of(session: &str, folder: &str) -> Value {
        json!({
            "type": "user", "uuid": session.replace("7b1c2d3e", "20000000"), "parentUuid": null,
            "sessionId": session, "cwd": folder, "version": "2.1.0", "isSidechain": false,
            "timestamp": "2030-01-01T00:00:01.000Z", "promptId": "p-1",
            "message": {"role": "user", "content": "count the pears"},
        })
    }

    /// A line of a transcript of a worker of the session, which works in `folder`. It is an answer, of which an event is made:
    /// of the prompt of a worker there is none.
    fn line_of_a_worker(folder: &str) -> Vec<u8> {
        let mut line = Self::line_in(folder);
        line["type"] = json!("assistant");
        line["isSidechain"] = json!(true);
        line["agentId"] = json!("a0000000000000001");
        line["uuid"] = json!("30000000-0000-4000-8000-000000000001");
        line["requestId"] = json!("req_1");
        line["message"] = json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-haiku-5-5",
            "content": [{"type": "text", "text": "twelve"}], "stop_reason": "end_turn",
            "usage": {"input_tokens": 2, "output_tokens": 3, "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0},
        });
        format!("{line}\n").into_bytes()
    }

    /// Whether the lines, which were left before, would be left again.
    fn leaves(&self, lines: &[u8]) -> bool {
        let leaving = self.hub.hub.leaving().expect("the hub has a picture");
        leaving.leaves(lines)
    }

    /// Whether the lines are taken within a few ticks, once the folders answer.
    fn takes(&mut self, lines: &[u8]) -> bool {
        (0..3).any(|_| {
            self.asks_again();
            self.leaves(lines);
            self.case.is_at_rest();
            self.imports_lines(lines)
        })
    }

    /// Writes that Hive launched the session in [`HERE`], into a run with an id that the launch made, and that it began there
    /// where `began` says so.
    fn launches(&mut self, began: bool) {
        let mut other = Self::new(None);
        other.knows(HERE);
        assert_eq!(other.posts(1, &starts(HERE)).status, 200);
        let log = other.log();
        let of = |kind: &str| -> Value {
            let is_it = |text: &&String| text.contains(&format!("\"kind\":\"{kind}\""));
            let text = log.iter().find(is_it).expect("the hook starts it");
            serde_json::from_str(text).expect("an event")
        };
        let mut launched = of("session.started");
        let own = launched["run"].as_str().expect("an id").to_owned();
        launched["kind"] = json!("session.launched");
        launched["source"] = json!("hive");
        launched["data"] = json!({});
        let made = "019af463-8f9b-7001-8203-0405060708bb";
        let id = |field: &str| launched[field].as_str().expect("an id").to_owned();
        let tree = Tree::new(
            made.parse().expect("an id"),
            id("agent").parse().expect("an id"),
            id("session").parse().expect("an id"),
        );
        let mut events = vec![launched];
        if began {
            self.hub.hub.launched_by(Arc::new(Launch(tree)));
            events.splice(..0, [of("run.started"), of("agent.started")]);
        }
        let texts = events
            .iter()
            .map(|event| event.to_string().replace(&own, made));
        let grown = self.hub.hub.grow(texts.collect());
        grown.expect("the log takes them");
    }

    fn imports_lines(&mut self, lines: &[u8]) -> bool {
        match hands(&mut self.hub.hub, lines) {
            Ok(()) => true,
            Err(not) if not.is_taken_later() => false,
            Err(not) => panic!("{not}: {RULES}"),
        }
    }

    /// How often the log says what the disk said of [`AWAY`].
    fn records_of_away(&self) -> usize {
        let recorded = self
            .log()
            .into_iter()
            .filter(|text| text.contains("workspace.recorded"));
        recorded
            .filter(|text| text.contains(&format!("\"folder\":\"{AWAY}\"")))
            .count()
    }
}

/// Hands `lines` of a file as the importer does.
fn hands<S: Store>(hub: &mut Hub<S>, lines: &[u8]) -> Result<(), NotWritten>
where
    S::Reader: Reader + Send + Sync,
{
    let handing = Handing {
        harness: HARNESS.to_owned(),
        source: Source::TranscriptImport,
        bytes: lines.to_vec(),
        file: Some(file()),
        resume: None,
        adding: Box::new(|_| Ok(Vec::new())),
    };
    let reading = hub.doors().read(&handing.bytes);
    let (waiting, _) = hub.hand(handing, reading).expect("it is taken");
    hub.written(waiting.kept_now())
}

/// What the daemon knows of the one session that it launched.
struct Launch(Tree);

impl Launches for Launch {
    fn version(&self, _: &str, _: &str) -> Option<HarnessVersion> {
        None
    }

    fn tree(&self, _: &str, session: &str) -> Option<Tree> {
        (session == SESSION).then_some(self.0)
    }
}

/// The folder of the transcripts that the test hands.
fn file() -> Folder {
    Folder::new("/home/ada/.hive").expect("a folder")
}

fn stamp(n: i64) -> Stamp {
    let at = Timestamp::from_unix_millis(START + 1_000 * n).expect("a time");
    let seed = u8::try_from(n).expect("a small number");
    Stamp {
        at,
        seed: [seed; SEED_BYTES],
    }
}

/// The hook by which the session [`SESSION`] starts in `folder`.
fn starts(folder: &str) -> Value {
    json!({
        "session_id": SESSION,
        "transcript_path": format!("/home/ada/.claude/projects/shop/{SESSION}.jsonl"),
        "cwd": folder,
        "hook_event_name": "SessionStart",
        "source": "startup",
    })
}

const SESSION: &str = "7b1c2d3e-0000-4000-8000-000000000001";

/// Another one, of which lines may stand in the same transcript.
const OTHER: &str = "7b1c2d3e-0000-4000-8000-000000000002";

/// A third one, of which the log holds nothing.
const THIRD: &str = "7b1c2d3e-0000-4000-8000-000000000003";

const GIVES_UP: Does = Does::GivesUp(io::ErrorKind::TimedOut);

/// Each line of a transcript names the folder of its session. It is left while no answer came for that folder. A folder that the
/// system gave up is told by its text, since the search of the ingest finds nothing there either.
#[test]
fn a_transcript_is_left_until_somebody_knows_its_folder() {
    let transcript = |node: &mut Node| {
        let is_taken = node.imports();
        node.case.is_at_rest();
        is_taken
    };
    // It is only not read yet.
    let mut node = Node::new(None);
    assert!(!transcript(&mut node), "{RULES}");
    assert!(transcript(&mut node), "the next tick takes it: {RULES}");
    let is_resolved = |node: &Node| {
        let texts = node.log().into_iter();
        let recorded = texts.filter(|text| text.contains("workspace.recorded"));
        let resolved: Vec<_> = recorded
            .map(|text| text.contains("\"resolved\":\""))
            .collect();
        assert_eq!(resolved.len(), 1, "it is recorded once: {RULES}");
        resolved[0]
    };
    assert!(is_resolved(&node), "{RULES}");
    // Somebody asked for the folder long ago, and something else may stand there by now.
    let mut node = Node::new(None);
    node.knows(AWAY);
    assert!(!transcript(&mut node), "{RULES}");
    assert!(transcript(&mut node), "{RULES}");
    let mut node = Node::new(None);
    assert!(!transcript(&mut node), "{RULES}");
    node.case.passes_by(2 * LATELY);
    assert!(!transcript(&mut node), "the answer is old: {RULES}");
    assert!(transcript(&mut node), "{RULES}");
    // The system gave it up.
    let mut node = Node::new(Some(GIVES_UP));
    assert!(!transcript(&mut node), "{RULES}");
    assert!(transcript(&mut node), "{RULES}");
    assert!(!is_resolved(&node), "{RULES}");
}

/// The log holds the session, and its transcript names one more folder. No later line may name that one, so the line is left
/// for a tick where the folder only was not read yet. It waits for none that gives no answer, and for none that is recorded.
#[test]
fn a_transcript_of_a_session_that_goes_on_waits_for_no_dead_folder() {
    let goes_on_in_away = |does: Option<Does>| {
        let mut node = Node::new(does);
        node.knows(HERE);
        assert_eq!(node.posts(1, &starts(HERE)).status, 200);
        node
    };
    let mut node = goes_on_in_away(None);
    assert!(!node.imports(), "nobody read it yet: {RULES}");
    node.case.is_at_rest();
    assert!(node.imports(), "{RULES}");
    assert_eq!(node.records_of_away(), 1, "{RULES}");
    node.case.passes_by(2 * LATELY);
    assert!(node.imports(), "it is recorded: {RULES}");

    let mut node = goes_on_in_away(Some(Does::Hangs));
    let away = Reported::by_a_hook(Folder::new(AWAY).expect("a folder"));
    node.case.picture.look_at(&away, LATELY);
    assert_eq!(node.case.picture.silent().len(), 1, "the premise");
    assert!(node.imports(), "{RULES}");
    assert_eq!(node.records_of_away(), 0, "{RULES}");
    node.case.disk.turns(AWAY, None);
    node.case.is_at_rest();
}

/// The transcripts of the workers of a session name it too, each with the folder in which the worker works. Whichever is taken
/// first opens the run and says by its folder whose it is. So the first one that was left goes first, also where it grew
/// meanwhile, and the others wait for it though their folders are known. Those of another session do not.
#[test]
fn the_first_file_of_a_session_that_was_left_opens_its_run() {
    let own = format!("{}\n", Node::line_in(AWAY)).into_bytes();
    for (first, second) in [
        (own.clone(), Node::line_of_a_worker(HERE)),
        (own, Node::line_of_a_worker(AWAY)),
        (
            Node::line_of_a_worker(AWAY),
            format!("{}\n", Node::line_in(HERE)).into_bytes(),
        ),
    ] {
        let mut node = Node::new(None);
        let third = format!("{}\n", Node::line_of(THIRD, HERE)).into_bytes();
        assert!(!node.imports_lines(&third), "nobody read it yet: {RULES}");
        assert!(!node.imports_lines(&first), "{RULES}");
        node.case.is_at_rest();
        // Both folders are known from here on, as where a reader is done before the next file comes.
        assert!(!node.imports_lines(&second), "the first one waits: {RULES}");
        assert!(node.leaves(&second), "{RULES}");
        assert!(node.imports_lines(&third), "another session: {RULES}");
        let grown = [&first[..], &first[..]].concat();
        node.case.passes_by(2 * LATELY);
        assert!(!node.imports_lines(&grown), "the answer is old: {RULES}");
        node.case.is_at_rest();
        assert!(!node.imports_lines(&second), "it keeps its place: {RULES}");
        assert!(node.takes(&grown), "{RULES}");
        assert!(node.takes(&second), "{RULES}");
    }
}

/// The importer comes no more to the file that was left first, as somebody removed it. The others of its session wait for it no
/// longer than the daemon knows of it.
#[test]
fn a_file_that_is_gone_holds_no_other_one_up() {
    let mut node = Node::new(Some(Does::Hangs));
    let second = Node::line_of_a_worker(HERE);
    assert!(!node.imports(), "{RULES}");
    assert!(!node.imports_lines(&second), "{RULES}");
    node.case.is_back(HERE);
    looks(&mut node, FORGOTTEN_AFTER - 1);
    assert!(node.leaves(&second), "{RULES}");
    looks(&mut node, 1);
    assert!(!node.leaves(&second), "{RULES}");
    assert!(node.imports_lines(&second), "{RULES}");
}

/// The transcripts of two sessions begin with the same line, as those of two sessions that go on from one summary. Neither takes
/// the place of the other, and neither goes with the other one.
#[test]
fn files_that_begin_alike_have_a_place_each() {
    let begins = "{\"type\":\"summary\",\"summary\":\"pears\",\"leafUuid\":\"p-0\"}\n";
    let line = |session: &str, folder: &str| format!("{}\n", Node::line_of(session, folder));
    let first = format!("{begins}{}", line(SESSION, AWAY));
    let other = format!("{begins}{}", line(OTHER, HERE));
    let worker = Node::line_of_a_worker(HERE);
    let mut node = Node::new(Some(Does::Hangs));
    assert!(!node.imports_lines(first.as_bytes()), "{RULES}");
    assert!(!node.imports_lines(other.as_bytes()), "{RULES}");
    node.case.is_back(HERE);
    assert!(!node.imports_lines(&worker), "it goes behind: {RULES}");
    assert!(node.imports_lines(other.as_bytes()), "{RULES}");
    assert!(
        !node.imports_lines(&worker),
        "it goes behind still: {RULES}"
    );
    node.is_back();
    assert!(node.takes(first.as_bytes()), "{RULES}");
    assert!(node.takes(&worker), "{RULES}");

    // One that holds what stood in both has the first of the two places, and waits for neither.
    let mut node = Node::new(None);
    for lines in [&first, &other] {
        assert!(!node.imports_lines(lines.as_bytes()), "{RULES}");
    }
    node.case.is_at_rest();
    let both = first + &line(OTHER, HERE);
    assert!(node.imports_lines(both.as_bytes()), "{RULES}");
}

/// The store keeps nothing for a while, so each tick ends at the first part that it hands and comes to no file behind that. The files
/// that are left keep their places meanwhile. A part that is refused for good holds nobody up for good all the same.
#[test]
fn a_file_keeps_its_place_while_the_looks_are_cut_short() {
    let mut node = Node::new(Some(Does::Hangs));
    let second = Node::line_of_a_worker(HERE);
    assert!(!node.imports(), "{RULES}");
    assert!(!node.imports_lines(&second), "{RULES}");
    node.case.is_back(HERE);
    looks_as(&mut node, FORGOTTEN_AFTER * (CUT_SHORT - 1), true);
    assert!(
        !node.imports_lines(&second),
        "it goes behind still: {RULES}"
    );
    looks_as(&mut node, FORGOTTEN_AFTER, true);
    assert!(!node.leaves(&second), "{RULES}");
    assert!(node.imports_lines(&second), "{RULES}");
}

/// The file of the session is written anew while it is left, with fewer lines than before. It keeps its place, and waits for nothing
/// of what stood in it.
#[test]
fn a_file_that_is_cut_while_it_is_left_keeps_its_place() {
    let mut node = Node::new(Some(Does::Hangs));
    let second = Node::line_of_a_worker(HERE);
    let line = format!("{}\n", Node::line_in(AWAY));
    assert!(!node.imports_lines(line.repeat(2).as_bytes()), "{RULES}");
    assert!(!node.imports_lines(&second), "{RULES}");
    node.case.is_back(HERE);
    let cut = line.as_bytes();
    assert!(!node.leaves(cut), "nobody handed it: {RULES}");
    assert!(!node.imports_lines(cut), "{RULES}");
    // What stood in it is forgotten by then, and not the place.
    for _ in 0..2 {
        looks(&mut node, FORGOTTEN_AFTER - 1);
        assert!(node.leaves(cut), "{RULES}");
        assert!(node.leaves(&second), "it goes first still: {RULES}");
    }
    node.is_back();
    assert!(node.takes(cut), "{RULES}");
    assert!(node.takes(&second), "{RULES}");

    // Its folder is known by then: it does not wait behind what stood in it.
    let mut node = Node::new(None);
    assert!(!node.imports_lines(line.repeat(2).as_bytes()), "{RULES}");
    node.case.is_at_rest();
    assert!(node.imports_lines(cut), "{RULES}");
}

/// The job of the first file ends well, and the store does not keep it, as where the disk is full. So the file stands before the
/// others of its session until it was handed again.
#[test]
fn a_file_keeps_its_place_until_the_store_kept_its_job() {
    let node = Node::new(None);
    for folder in [AWAY, HERE] {
        let folder = Folder::new(folder).expect("a folder");
        let folder = Reported::in_a_transcript(folder, file());
        node.case.picture.look_at(&folder, LATELY);
    }
    node.case.is_at_rest();
    let mut other = Node::new(None);
    other.knows(HERE);
    assert_eq!(other.posts(1, &starts(HERE)).status, 200);
    // The next job of the writer looks at what the hook wrote.
    assert!(!other.imports(), "nobody read it yet: {RULES}");
    let with_the_hook = lock(&other.hub.hub.viewed);
    let run = *with_the_hook.tree.runs().first().expect("that of the hook");
    let in_the_run = Runs::from([(session(), run.id)]);
    let hub = &node.hub.hub;
    let through = hub.through().seeing(hub.picture()).beside(Some(file()));
    let without = lock(&hub.viewed);
    let job_of = |lines: &[u8], folder: &str, tree: &hive_store::projections::tree::Tree| {
        let part = InItsJob::new(hub.folders.clone().expect("the hub has a picture"));
        let of = Of {
            tree,
            through: &through,
            node: hub.installation.node,
            runs: &in_the_run,
        };
        let taken = part.leaves(lines, &mut [seen_in(folder, of.node)], &of);
        taken.is_ok().then_some(part)
    };
    let without = &without.tree;
    assert!(job_of(b"own\n", AWAY, without).is_some(), "the premise");
    assert!(job_of(b"worker\n", HERE, without).is_none(), "{RULES}");
    // A hook opened the run in a job before the next one, and the store kept neither.
    let filed = job_of(b"own\n", AWAY, &with_the_hook.tree);
    assert!(filed.is_some(), "the log holds the run: {RULES}");
    assert!(job_of(b"worker\n", HERE, without).is_none(), "{RULES}");
    let again = job_of(b"own\n", AWAY, without).expect("nothing stands before it");
    again.is_taken();
    assert!(job_of(b"worker\n", HERE, without).is_some(), "{RULES}");
}

/// The step of a job at which the store breaks, by how many go well before it, and whether the job panics there.
type Breaks = Arc<Mutex<Option<(usize, bool)>>>;

/// A store that breaks at one step of a job: a write of it, or the commit.
struct Breaking {
    store: MemoryStore,
    breaks: Breaks,
    /// What the job wrote.
    wrote: Vec<Wrote>,
}

/// One write of a job, to do again.
type Wrote = Box<dyn FnOnce(&mut MemoryStore) -> Result<(), StoreError> + Send>;

impl Breaking {
    fn step(&self) -> Result<(), StoreError> {
        let mut breaks = lock(&self.breaks);
        let Some((well, panics)) = *breaks else {
            return Ok(());
        };
        *breaks = well.checked_sub(1).map(|well| (well, panics));
        if well > 0 {
            return Ok(());
        }
        drop(breaks);
        assert!(!panics, "the step of the test");
        Err(StoreError::new("the disk is full"))
    }
}

impl Writer for Breaking {
    fn store(&self) -> StoreId {
        Writer::store(&self.store)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.step()?;
        let again = batch.clone();
        self.wrote
            .push(Box::new(|store| store.append(again).map(drop)));
        self.store.append(batch)
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        self.step()?;
        let again = name.clone();
        self.wrote.push(Box::new(move |store| {
            store.claim(project, &again, run).map(drop)
        }));
        self.store.claim(project, name, run)
    }
}

impl Blobs for Breaking {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        self.store.put(body)
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        self.store.get(body)
    }
}

impl Store for Breaking {
    type Reader = MemoryReader;

    fn reader(&self) -> MemoryReader {
        self.store.reader()
    }
}

/// Runs each job at once over a copy of the store, and has the store take what it wrote where nothing broke.
#[derive(Clone)]
struct TakesBack(Arc<Mutex<Breaking>>);

impl Keeper for TakesBack {
    type Writer = Breaking;

    fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), Busy>
    where
        R: Send + 'static,
        J: FnOnce(&mut Breaking) -> Result<R, StoreError> + Send + 'static,
        D: FnOnce(Result<R, StoreError>) + Send + 'static,
    {
        let mut kept = lock(&self.0);
        let mut writer = Breaking {
            store: kept.store.copy(),
            breaks: Arc::clone(&kept.breaks),
            wrote: Vec::new(),
        };
        let took = catch_unwind(AssertUnwindSafe(|| {
            let took = job(&mut writer)?;
            writer.step()?;
            for again in std::mem::take(&mut writer.wrote) {
                again(&mut kept.store)?;
            }
            Ok(took)
        }));
        drop(kept);
        if let Ok(took) = took {
            done(took);
        }
        Ok(())
    }

    fn own_view(writer: &Breaking, read: &mut dyn FnMut(&dyn Reader)) {
        read(&writer.reader());
    }
}

/// A daemon whose store breaks where `breaks` says so.
fn breaking(case: &Case, breaks: &Breaks) -> Hub<Breaking> {
    let over = |store| Breaking {
        store,
        breaks: Arc::clone(breaks),
        wrote: Vec::new(),
    };
    let mut hub = hub_over(3, over, |parts, _| Hub::new(parts)).hub;
    hub.go_by(&case.picture);
    let keeps = |store| Ok((TakesBack(Arc::new(Mutex::new(store))), ()));
    hub.hand_over(keeps).expect("it starts");
    hub
}

/// Hands `lines` as the importer does in a tick, and says whether they are taken. An error is one that ends the tick.
fn is_taken(hub: &mut Hub<Breaking>, case: &Case, lines: &[u8]) -> Result<bool, NotWritten> {
    let took = hands(hub, lines);
    case.is_at_rest();
    match took {
        Ok(()) => Ok(true),
        Err(not) if not.is_taken_later() => Ok(false),
        Err(not) => Err(not),
    }
}

/// The store breaks at whatever step of the job that takes the first file of a session, by an error or by a panic. The importer
/// hands the file again, and until the store kept it the file of a worker goes behind it.
#[test]
fn a_file_goes_first_still_wherever_the_store_breaks_in_its_job() {
    let own = format!("{}\n", Node::line_in(AWAY)).into_bytes();
    let worker = Node::line_of_a_worker(HERE);
    for panics in [false, true] {
        let mut well = 0;
        loop {
            let (case, breaks) = (Case::with([AWAY, HERE]), Breaks::default());
            let mut hub = breaking(&case, &breaks);
            let mut takes = |lines: &[u8]| is_taken(&mut hub, &case, lines);
            for lines in [&own, &worker] {
                let took = takes(lines).expect("the store is well");
                assert!(!took, "nobody read it yet: {RULES}");
            }
            *lock(&breaks) = Some((well, panics));
            let took = takes(&own);
            if lock(&breaks).take().is_some() {
                assert!(took.expect("the store is well"), "{RULES}");
                break;
            }
            assert!(took.is_err(), "the premise, {well}");
            let took = takes(&worker).expect("the store is well again");
            assert!(!took, "it goes behind the other, {well}: {RULES}");
            for lines in [&own, &worker] {
                let took = takes(lines).expect("the store is well again");
                assert!(took, "{well}: {RULES}");
            }
            well += 1;
        }
        assert!(well > 2, "the job writes, and is kept: {well}");
    }
}

/// Numbers that look drawn, the same in each run of the test.
struct Drawn(u64);

impl Drawn {
    fn below(&mut self, most: usize) -> usize {
        for (shift, left) in [(13, true), (7, false), (17, true)] {
            self.0 ^= if left {
                self.0 << shift
            } else {
                self.0 >> shift
            };
        }
        usize::try_from(self.0 >> 11).expect("a number") % most
    }
}

/// Two sessions with workers, whose folders come and go, on a store that breaks now and then. Whatever comes to pass, the file of a
/// session that was handed first is the one that opens its run.
#[test]
fn the_first_file_opens_the_run_whatever_folder_or_store_breaks() {
    for world in 1..=60 {
        let mut drawn = Drawn(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(world));
        let mut files = Vec::new();
        for session in [SESSION, OTHER] {
            let folder = |drawn: &mut Drawn| [AWAY, HERE][drawn.below(2)];
            let own = format!("{}\n", Node::line_of(session, folder(&mut drawn)));
            files.push((session, own));
            for worker in 1..=drawn.below(4) {
                let line = Node::line_of_a_worker(folder(&mut drawn));
                let line = String::from_utf8(line).expect("a text");
                let line = line
                    .replace(SESSION, session)
                    .replace("a0000000000000001", &format!("a000000000000000{worker}"))
                    .replace("30000000", &format!("3000000{worker}"));
                files.push((session, line));
            }
        }
        let (case, breaks) = (Case::with([AWAY, HERE]), Breaks::default());
        let mut hub = breaking(&case, &breaks);
        let (mut first, mut opened) = (BTreeMap::new(), BTreeMap::new());
        let mut left: Vec<usize> = (0..files.len()).collect();
        for tick in 0..60 {
            let is_well = tick >= 40;
            if tick == 40 {
                case.disk.turns(AWAY, None);
                case.is_at_rest();
                case.passes_by(AGAIN);
            } else if !is_well && drawn.below(4) == 0 {
                case.disk
                    .turns(AWAY, (drawn.below(2) == 0).then_some(Does::Hangs));
            }
            hub.leaving().expect("the hub has a picture").asks_again();
            // Not in the order of the last tick, as where a walk finds other files first.
            for at in (0..left.len()).rev() {
                left.swap(at, drawn.below(at + 1));
            }
            for file in left.clone() {
                let (session, lines) = &files[file];
                first.entry(*session).or_insert(file);
                let breaks_now = !is_well && drawn.below(3) == 0;
                *lock(&breaks) = breaks_now.then(|| (drawn.below(5), drawn.below(8) == 0));
                let took = hands(&mut hub, lines.as_bytes());
                *lock(&breaks) = None;
                match took {
                    Ok(()) => {
                        opened.entry(*session).or_insert(file);
                        left.retain(|other| *other != file);
                    }
                    Err(not) if not.is_taken_later() => {}
                    // The importer ends its tick there.
                    Err(_) => break,
                }
            }
            if is_well {
                case.is_at_rest();
            }
        }
        assert!(left.is_empty(), "{world}, {left:?}: {RULES}");
        assert_eq!(opened, first, "{world}: {RULES}");
        case.disk.turns(AWAY, None);
        case.is_at_rest();
    }
}

/// The importer comes to a file that rests once in twelve looks, and may miss it, as where another program holds it. It keeps its
/// place before the other files of its session.
#[test]
fn a_file_that_the_importer_misses_keeps_its_place() {
    let mut node = Node::new(Some(Does::Hangs));
    let second = Node::line_of_a_worker(HERE);
    assert!(!node.imports(), "{RULES}");
    assert!(!node.imports_lines(&second), "{RULES}");
    node.case.is_back(HERE);
    for missed in 0..4 {
        assert!(node.leaves(&second), "{missed}: {RULES}");
        looks(&mut node, HEAD_TICKS);
    }
    assert!(!node.imports(), "it is there again: {RULES}");
    assert!(!node.imports_lines(&second), "{RULES}");
}

/// A session that ended long ago goes on in one more folder. The job brings its run back into the tree of the writer, and that
/// does not hold it any more by the next look of the importer. The lines wait for no dead folder all the same.
#[test]
fn a_session_whose_run_folded_waits_for_no_dead_folder() {
    let mut node = Node::new(Some(Does::Dawdles));
    node.knows(HERE);
    assert_eq!(node.posts(1, &starts(HERE)).status, 200);
    let lines = format!("{}\n", Node::line_in(AWAY)).into_bytes();
    assert!(!node.imports_lines(&lines), "nobody read it yet: {RULES}");
    lock(&node.hub.hub.viewed).tree = Default::default();
    assert!(node.leaves(&lines), "it may answer at once: {RULES}");
    node.case.passes_by(2 * LATELY);
    node.asks_again();
    assert_eq!(node.case.picture.silent().len(), 1, "the premise");
    assert!(!node.leaves(&lines), "{RULES}");
    node.case.disk.turns(AWAY, None);
    node.case.is_at_rest();
}

/// The log holds the run already, so no file of the session says any more whose it is, and none waits for another.
#[test]
fn a_file_of_a_session_that_goes_on_waits_for_no_other_one() {
    let mut node = Node::new(None);
    node.knows(HERE);
    assert_eq!(node.posts(1, &starts(HERE)).status, 200);
    assert!(!node.imports(), "nobody read it yet: {RULES}");
    assert!(node.imports_lines(&Node::line_of_a_worker(HERE)), "{RULES}");
}

/// Hive launched a session into a run whose id the launch made. The log holds that run, so its transcript waits for no folder that
/// gives no answer. Nor does that of a worker of it whose first lines hold a prompt alone, of which no event is made.
#[test]
fn a_transcript_of_a_launched_session_waits_for_no_dead_folder() {
    let mut node = Node::new(Some(Does::Hangs));
    node.launches(true);
    let away = Reported::by_a_hook(Folder::new(AWAY).expect("a folder"));
    node.case.picture.look_at(&away, LATELY);
    assert_eq!(node.case.picture.silent().len(), 1, "the premise");
    let mut line = Node::line_in(AWAY);
    line["isSidechain"] = json!(true);
    line["agentId"] = json!("a0000000000000001");
    let (line, before) = (format!("{line}\n"), node.hub.texts());
    assert!(node.imports_lines(line.as_bytes()), "{RULES}");
    assert_eq!(node.hub.texts(), before, "the premise");
    assert!(node.imports(), "{RULES}");
    let runs = node.log().into_iter();
    let runs = runs.filter(|text| text.contains("\"kind\":\"run.started\""));
    assert_eq!(runs.count(), 1, "it is the run of the launch: {RULES}");
}

/// The log holds that Hive launched the session, and no run of it: it never began, or its harness ended before it said so. The run is
/// opened around its transcript then, so that waits for its folder as any other.
#[test]
fn a_transcript_of_a_launch_that_never_began_waits_for_its_folder() {
    let mut node = Node::new(Some(Does::Hangs));
    node.launches(false);
    let away = Reported::by_a_hook(Folder::new(AWAY).expect("a folder"));
    node.case.picture.look_at(&away, LATELY);
    assert_eq!(node.case.picture.silent().len(), 1, "the premise");
    assert!(!node.imports(), "{RULES}");
    node.is_back();
    assert!(node.imports(), "{RULES}");
    assert_eq!(node.records_of_away(), 1, "{RULES}");
}

/// Whoever hands lines of a file learns with no job whether they would be left again: they are, and so is the file that grew, for
/// as long as nobody knows the folder. Of a file that only begins alike nothing is known.
#[test]
fn lines_that_were_left_are_known_without_a_job() {
    let mut node = Node::new(Some(Does::Hangs));
    let begins = "{\"type\":\"summary\",\"summary\":\"pears\",\"leafUuid\":\"p-0\"}";
    let lines = |folders: &[&str]| -> Vec<u8> {
        let of_one = |folder: &&str| format!("{}\n", Node::line_in(folder));
        let rest: String = folders.iter().map(of_one).collect();
        format!("{begins}\n{rest}").into_bytes()
    };
    let leaves = |node: &Node, lines: &[u8]| {
        let leaving = node.hub.hub.leaving().expect("the hub has a picture");
        leaving.leaves(lines)
    };
    assert!(!leaves(&node, &lines(&[AWAY])), "nobody handed it: {RULES}");
    assert!(!node.imports_lines(&lines(&[AWAY])), "{RULES}");
    assert!(leaves(&node, &lines(&[AWAY])), "{RULES}");
    assert!(leaves(&node, &lines(&[AWAY, HERE])), "it grew: {RULES}");
    let other = "/work/till";
    assert_eq!(other.len(), AWAY.len(), "its lines are as long");
    assert!(!leaves(&node, &lines(&[other])), "another file: {RULES}");
    assert!(!leaves(&node, &lines(&[])), "it is shorter now: {RULES}");
    node.is_back();
    // Somebody asks for it as an input of a file does, which is not as the drain does.
    leaves(&node, &lines(&[AWAY]));
    node.case.is_at_rest();
    assert!(!leaves(&node, &lines(&[AWAY])), "it answers: {RULES}");
    assert!(node.imports_lines(&lines(&[AWAY])), "{RULES}");
}

/// The folder of each session in the lines is asked for as they are left, so that the readers bring all of them together.
#[test]
fn lines_of_two_sessions_are_left_once() {
    let mut node = Node::new(None);
    let lines = [(SESSION, AWAY), (OTHER, HERE)]
        .map(|(session, folder)| format!("{}\n", Node::line_of(session, folder)))
        .concat();
    assert!(!node.imports_lines(lines.as_bytes()), "{RULES}");
    node.case.is_at_rest();
    assert!(node.imports_lines(lines.as_bytes()), "{RULES}");
}

/// The importer looks at its transcripts so many times.
fn looks(node: &mut Node, looks: u64) {
    looks_as(node, looks, false);
}

/// The same, each look cut short where `is_cut` says so.
fn looks_as(node: &mut Node, looks: u64, is_cut: bool) {
    for _ in 0..looks {
        let at = Timestamp::from_unix_millis(START).expect("a time");
        node.hub.hub.looked(Look {
            harness: HARNESS.to_owned(),
            grown: Default::default(),
            found: Default::default(),
            left: Default::default(),
            began: at,
            ended: at,
            whole: !is_cut,
            is_cut,
            records: Default::default(),
        });
    }
}

/// Each pass of the drain asks for the folder of what was left, however long that is ago. It ends with the lines: once they were
/// taken, and once the importer comes to them no more.
#[test]
fn a_folder_is_asked_for_as_long_as_lines_are_left_for_it() {
    let mut node = Node::new(None);
    assert!(!node.goes_on_asking_for(AWAY), "the premise");
    assert!(!node.imports(), "{RULES}");
    node.case.is_at_rest();
    node.case.passes_by(20 * LATELY);
    assert!(node.goes_on_asking_for(AWAY), "{RULES}");
    assert!(node.imports(), "it is known at once: {RULES}");
    assert!(!node.goes_on_asking_for(AWAY), "they were taken: {RULES}");

    let mut node = Node::new(None);
    assert!(!node.imports(), "{RULES}");
    node.knows(HERE);
    assert_eq!(node.posts(1, &starts(HERE)).status, 200);
    assert!(node.imports(), "a hook opened its run: {RULES}");
    assert!(!node.goes_on_asking_for(AWAY), "they were taken: {RULES}");

    let mut node = Node::new(None);
    assert!(!node.imports(), "{RULES}");
    let lines = format!("{}\n", Node::line_in(AWAY));
    looks(&mut node, FORGOTTEN_AFTER - 1);
    let leaving = node.hub.hub.leaving().expect("the hub has a picture");
    leaving.leaves(lines.as_bytes());
    looks(&mut node, FORGOTTEN_AFTER - 1);
    assert!(node.goes_on_asking_for(AWAY), "it came to them: {RULES}");
    looks(&mut node, 1);
    assert!(
        !node.goes_on_asking_for(AWAY),
        "their file is gone: {RULES}"
    );
}

/// A file that was left and grew by a line of one more session is left whole, and the folder of that one is asked for too as long as
/// the importer comes to the file. Nothing is asked for any more once the file was taken, also not for what stood in it before.
#[test]
fn a_file_that_grew_while_it_was_left_is_asked_for_as_it_is_now() {
    let mut node = Node::new(Some(Does::Hangs));
    let line = |session: &str, folder: &str| format!("{}\n", Node::line_of(session, folder));
    let lines = [
        line(SESSION, AWAY),
        line(SESSION, AWAY) + &line(OTHER, HERE),
    ];
    for lines in &lines {
        assert!(!node.imports_lines(lines.as_bytes()), "{RULES}");
    }
    for _ in 0..2 {
        looks(&mut node, FORGOTTEN_AFTER - 1);
        let leaving = node.hub.hub.leaving().expect("the hub has a picture");
        assert!(leaving.leaves(lines[1].as_bytes()), "{RULES}");
    }
    node.is_back();
    assert!(node.goes_on_asking_for(HERE), "{RULES}");
    assert!(node.imports_lines(lines[1].as_bytes()), "{RULES}");
    assert!(!node.goes_on_asking_for(AWAY), "{RULES}");
}

/// A drive hangs, and so many folders on it were asked for that nobody asks below it any more. Of a folder to which a link leads
/// there the picture knows then that nothing answers, and nobody asked for it. That is no word of the system, so the lines are left
/// until the drive is back, and the session is recorded with the folder that the link leads to.
#[test]
fn a_transcript_behind_a_link_to_a_drive_that_hangs_is_left() {
    let mut node = Node::with_a_drive();
    node.loses_its_drive();
    let lines = format!("{}\n", Node::line_in(NEAR));
    let near = Reported::in_a_transcript(Folder::new(NEAR).expect("a folder"), file());
    for tick in 0..3 {
        assert!(!node.imports_lines(lines.as_bytes()), "{tick}: {RULES}");
        node.case.is_back(NEAR);
        let not = node.case.picture.reported(&near).expect_err("it hangs");
        let NotRead { why: Some(why), .. } = not else {
            panic!("the premise, {tick}: nobody knows more than that no answer came");
        };
        assert!(!why.is_of_the_disk(), "{why}");
        node.asks_again();
    }
    node.case.disk.turns(DRIVE, None);
    node.case.is_at_rest();
    node.case.passes_by(AGAIN);
    let is_taken = (0..4).any(|_| {
        node.asks_again();
        node.case.is_at_rest();
        node.imports_lines(lines.as_bytes())
    });
    assert!(is_taken, "the drive is back: {RULES}");
    let resolved = format!("\"resolved\":\"{KEPT}\"");
    assert!(
        node.log().iter().any(|text| text.contains(&resolved)),
        "{RULES}"
    );
}

/// The same drive, and a session that the log holds. Its transcript waits for no folder on that drive, be it one that nobody asked
/// for or one to which a link leads.
#[test]
fn a_session_that_goes_on_waits_for_nothing_on_a_drive_that_hangs() {
    for folder in [KEPT, NEAR] {
        let mut node = Node::with_a_drive();
        node.knows(HERE);
        assert_eq!(node.posts(1, &starts(HERE)).status, 200);
        node.loses_its_drive();
        let lines = format!("{}\n", Node::line_in(folder));
        for turn in [
            "while the first one is out",
            "once a reader followed the link",
        ] {
            assert!(
                node.imports_lines(lines.as_bytes()),
                "{folder}, {turn}: {RULES}"
            );
            if folder == NEAR {
                node.case.is_back(NEAR);
            }
        }
        node.case.disk.turns(DRIVE, None);
        node.case.is_at_rest();
    }
}

/// The link is asked for first, and its reading is out as the drive goes. However many other folders on it were asked for since, the
/// session waits only until the drive is known to give no answer.
#[test]
fn a_session_that_goes_on_does_not_wait_for_a_link_whose_reading_is_out() {
    let near = Reported::in_a_transcript(Folder::new(NEAR).expect("a folder"), file());
    for others in 0..=3 * MISSES {
        let mut node = Node::with_a_drive();
        node.knows(HERE);
        assert_eq!(node.posts(1, &starts(HERE)).status, 200);
        node.case.disk.turns(DRIVE, Some(Does::Hangs));
        assert!(node.case.picture.reported(&near).is_err(), "it is read");
        node.loses_so_much(others);
        let lines = format!("{}\n", Node::line_in(NEAR));
        assert!(
            node.imports_lines(lines.as_bytes()),
            "{others} others: {RULES}"
        );
        node.case.disk.turns(DRIVE, None);
        node.case.is_at_rest();
    }
}

/// The projects of a home that lists the one folder [`HERE`].
struct Lists(ProjectId);

impl Declarations for Lists {
    fn declared(&self, _node: NodeId, folder: &Spelling) -> Option<ProjectId> {
        (folder.text() == HERE).then_some(self.0)
    }
}

/// A worktree is there, and the drive of its repository gives up. Nobody knows its checkout then, and it is known where it lies. So
/// a session in it, also behind a link to it, has the project and the folder that the search of the ingest gives it.
#[test]
fn a_transcript_in_a_worktree_whose_repository_is_away_keeps_its_project() {
    let project: ProjectId = "019af463-8f9b-7001-8203-0405060708aa"
        .parse()
        .expect("an id");
    let run_of = |folder: &str, by_the_picture: bool| {
        let case = Case::with([HERE, AWAY]);
        case.writes(
            "/Volumes/Kept/shop/.git/worktrees/till/commondir",
            "../..\n",
        );
        let git = "gitdir: /Volumes/Kept/shop/.git/worktrees/till\n";
        case.writes(&format!("{HERE}/.git"), git);
        case.disk.leads(NEAR, HERE);
        case.disk.turns(DRIVE, Some(GIVES_UP));
        let mut node = Node::of(case);
        if !by_the_picture {
            node.hub.hub.folders = None;
        }
        node.hub.hub.declare(Arc::new(Lists(project)));
        node.hub.hub.resolve_on(Arc::clone(&node.case.disk) as _);
        let lines = format!("{}\n", Node::line_in(folder));
        let is_taken = (0..2).any(|_| {
            let is_taken = node.imports_lines(lines.as_bytes());
            node.case.is_at_rest();
            is_taken
        });
        assert!(is_taken, "{folder}: {RULES}");
        let texts = node.log();
        let of = |kind: &str, field: &str| {
            let text = texts.iter().find(|text| text.contains(kind));
            let event: Value = serde_json::from_str(text.expect("one")).expect("a text");
            event["data"][field].clone()
        };
        (
            of("run.started", "project"),
            of("workspace.recorded", "resolved"),
        )
    };
    for folder in [HERE, NEAR] {
        let itself = run_of(folder, false);
        assert_eq!(itself, (json!(project), json!(HERE)), "the premise");
        assert_eq!(run_of(folder, true), itself, "{folder}: {RULES}");
    }
}

/// A session as the input of a job names it.
fn session() -> SessionId {
    let id = "019af463-8f9b-7007-8203-040506070809";
    id.parse().expect("an id")
}

/// That session in `folder` of the node `at`.
fn seen_in(folder: &str, at: NodeId) -> Seen {
    let folder = Folder::new(folder).expect("a folder");
    let workspace = folder.workspace(at);
    Seen {
        session: session(),
        harness_id: hive_core::id::ExternalId::from_reported(SESSION).expect("an id"),
        folder: Some((folder, workspace)),
    }
}

/// A folder of which nobody knows is left out where the log holds the session. Where it does not the folder stays, as the run
/// would have no project for good: the job fails then.
#[test]
fn no_run_is_opened_without_the_folder_of_which_nobody_knows() {
    let mut node = Node::new(Some(Does::Hangs));
    node.knows(HERE);
    assert_eq!(node.posts(1, &starts(HERE)).status, 200);
    // The next job of the writer looks at what the hook wrote.
    assert!(node.imports(), "it waits for no dead folder: {RULES}");
    let hub = &node.hub.hub;
    let through = hub.through().seeing(hub.picture()).beside(Some(file()));
    let viewed = lock(&hub.viewed);
    let made = *viewed.tree.runs().first().expect("the run of the hook");
    for (runs, stays) in [
        (Runs::new(), true),
        (Runs::from([(session(), made.id)]), false),
    ] {
        let of = Of {
            tree: &viewed.tree,
            through: &through,
            node: hub.installation.node,
            runs: &runs,
        };
        let mut seen = [seen_in(AWAY, of.node)];
        goes_on(&mut seen, &of);
        assert_eq!(seen[0].folder.is_some(), stays, "{RULES}");
    }
}

/// A folder of another node is asked for by nobody here, and the ingest records none (`Ingest`). So nobody waits for one.
#[test]
fn nobody_waits_for_a_folder_of_another_node() {
    let node = Node::new(Some(GIVES_UP));
    let hub = &node.hub.hub;
    let through = hub.through().seeing(hub.picture()).beside(Some(file()));
    let folders = hub.folders.as_ref().expect("the hub has a picture");
    let viewed = lock(&hub.viewed);
    let here = hub.installation.node;
    let other: NodeId = "019af463-8f9b-7005-8203-040506070809"
        .parse()
        .expect("an id");
    for (at, is_left) in [(here, true), (other, false)] {
        let seen = seen_in(AWAY, at);
        let of = Of {
            tree: &viewed.tree,
            through: &through,
            node: here,
            runs: &Runs::new(),
        };
        let part = InItsJob::new(folders.clone());
        let left = part.leaves(b"", &mut [seen], &of).is_err();
        assert_eq!(left, is_left, "{at}: {RULES}");
    }
}

/// What was known of a folder can be a minute old by the time that the ingest asks for it. The job fails then, so that the store
/// takes back what it wrote.
#[test]
fn a_job_that_asks_for_what_nobody_knows_fails() {
    let asks_both = |door: &JobDoor| {
        for folder in [AWAY, HERE] {
            door.resolve(&Folder::new(folder).expect("a folder"));
        }
    };
    for is_known in [false, true] {
        let node = Node::new(None);
        let door = || node.hub.hub.through().seeing(node.hub.hub.picture());
        if is_known {
            asks_both(&door());
            node.case.is_at_rest();
        }
        let door = door();
        let asks = door.clone();
        let job = on_what_is_known(&door, move |_: &mut MemoryStore, _| {
            asks_both(&asks);
            Ok(Took::Written)
        });
        let took = job(
            &mut MemoryStore::new(StoreId::from_uuid(uuid::Uuid::nil())),
            InMemory::own_view,
        );
        assert_eq!(took.is_ok(), is_known, "JobDoor::is_known in through.rs");
    }
}

/// The answer for the folder of a session turns too old in the middle of the job that files it. The job fails, so that the store
/// takes back what it wrote, and the part is one to hand again, as any other that is left.
#[test]
fn a_part_whose_folder_is_known_no_more_by_the_end_of_its_job_is_left() {
    let mut node = Node::new(None);
    assert!(!node.imports(), "{RULES}");
    node.case.is_at_rest();
    let slow = node.case.is_slow_to_add_a_checkout();
    node.hub.hub.watch_checkouts(Arc::clone(&slow) as _);
    assert!(!node.imports(), "{RULES}");
    assert!(slow.was(), "the premise");
    node.case.is_at_rest();
    assert!(node.imports(), "{RULES}");
}
