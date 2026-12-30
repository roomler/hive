//! A session whose folder gives no answer, from its first hook until the folder answers, on the hub over a disk that the
//! test plays. The measure is the log of the same hooks in a folder that answers from the start.

use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use hive_adapter::{HarnessVersion, Tree};
use hive_api::contract::views::{Installation, SessionThatWaits, SessionsThatWait, WAIT_MOST};
use hive_api::server::Answer;
use hive_core::body::BodyRef;
use hive_core::event::Source;
use hive_core::event::workspace::Folder;
use hive_core::id::ProjectId;
use hive_core::name::RunName;
use hive_core::place::Spelling;
use hive_core::time::Timestamp;
use hive_rules::contract::Point;
use hive_rules::list::defined::Act;
use hive_store::contract::{
    Appended, BlobError, Blobs, Claim, MemoryReader, MemoryStore, Passed, Reader, Store, StoreId,
    Writer,
};
use hive_store::ingest::attribute::Declarations;
use hive_store::ingest::places::Resolve as _;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::*;
use crate::cli::hook::HARNESS_VERSION;
use crate::daemon::hub::asked::{Launched, Looked, WITHIN, no_bash, one_rule};
use crate::daemon::hub::testing::{
    COMMITS, Cutting, Hubbed, NOT_COMMITTED, PORT, hub_over, hub_with,
};
use crate::daemon::hub::{
    Hub, InOrder, NotWritten, Parts, Request, Served, Took, on_what_is_known,
};
use crate::daemon::keep::{Busy, InMemory, Keeper};
use crate::daemon::picture::tests::{BROKEN, Case, Does};
use crate::daemon::picture::{AGAIN, LATELY, MISSES, NotRead, Reported, Unread};
use crate::daemon::quiet::Look;
use crate::daemon::router::{NoPolicies, Policies};
use crate::daemon::ruled::Launches;
use crate::daemon::served::Handing;
use crate::daemon::spool::Note;
use crate::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use crate::daemon::taken::HOLD_TICKS;
use crate::daemon::waits::{BOUNDS, Bounds};
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::guards::HomeGuards;
use crate::sanitizer::tests::{HANDLE, Told, VALUE, guarding};

/// Where the rules are stated.
const RULES: &str = "the module docs of crates/hive/src/daemon/waits.rs and hub/waiting.rs";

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

/// A daemon of the test: its hub, its disk and its home.
struct Node {
    hub: Hubbed,
    case: Case,
    /// Its folder goes with it.
    home: Home,
}

impl Node {
    /// One whose folder does as `does` says from the start.
    fn new(does: Option<Does>) -> Self {
        Self::within(does, BOUNDS)
    }

    fn within(does: Option<Does>, bounds: Bounds) -> Self {
        Self::over(Home::new("waiting").expect("a home"), does, bounds)
    }

    /// The next one over the home of this one, which stopped. The log of the test does not outlive its daemon.
    fn starts_again(self, does: Option<Does>) -> Self {
        Self::over(self.home, does, BOUNDS)
    }

    fn over(home: Home, does: Option<Does>, bounds: Bounds) -> Self {
        let (waits, lines) = Waits::open(home.folder(), bounds);
        assert_eq!(lines, [""; 0]);
        Self::with(home, does, waits)
    }

    fn with(home: Home, does: Option<Does>, waits: Waits) -> Self {
        let case = Case::with([AWAY, HERE]);
        case.disk.turns(AWAY, does);
        Self::by(home, case, waits)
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
        let home = Home::new("waiting").expect("a home");
        let (waits, lines) = Waits::open(home.folder(), BOUNDS);
        assert_eq!(lines, [""; 0]);
        Self::by(home, case, waits)
    }

    fn by(home: Home, case: Case, waits: Waits) -> Self {
        let mut hub = hub_with(3, |parts: Parts<_>, _| Hub::new(parts));
        hub.hub.go_by(&case.picture, waits);
        Self { hub, case, home }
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

    /// The drain brings a hook of the spool.
    fn spools(&mut self, n: i64, body: &Value) -> Answer {
        let stamp = stamp(n).text();
        let host = format!("127.0.0.1:{PORT}");
        let body = body.to_string();
        let request = Request {
            method: "POST",
            path: &format!("/hooks/{HARNESS}"),
            query: "",
            headers: &[
                ("Host", &host),
                ("Authorization", &self.hub.token),
                (STAMP, &stamp),
            ],
            body: body.as_bytes(),
        };
        let note = Note::default();
        let served = self.hub.hub.serve_spooled(&request, &note, None, None);
        let Served::Waits(waiting) = served else {
            panic!("a hook of the spool is a job of the hub");
        };
        let answer = self.hub.hub.answer_kept(waiting.kept_now());
        self.case.is_at_rest();
        answer
    }

    fn asks(&mut self, path: &str, headers: &[(&str, &str)], body: &Value) -> Answer {
        let token = self.hub.token.clone();
        let body = body.to_string();
        let answer = self.hub.ask("POST", path, &token, headers, body.as_bytes());
        // What a reader brings stands before the next one comes.
        self.case.is_at_rest();
        answer
    }

    /// The sessions that wait, as the daemon tells the person of them.
    fn told(&mut self) -> Option<SessionsThatWait> {
        // The listener does so before it takes the lock.
        self.hub.hub.doors().asks();
        let token = self.hub.token.clone();
        let answer = self.hub.ask("GET", "/v1/installation", &token, &[], b"");
        let installation: Installation =
            serde_json::from_slice(&answer.body).expect("the installation");
        installation.waits
    }

    /// The vault of the home guards [`VALUE`] from now on.
    fn has_a_vault(&mut self) {
        let (sanitizer, ..) = guarding();
        self.is_guarded_by(sanitizer);
    }

    fn is_guarded_by(&mut self, sanitizer: HomeSanitizer) {
        sanitizer.ready();
        let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
        self.hub.hub.guarded_by(sanitizer, guards);
    }

    /// Hands what waits to the log where its folder answers, as the drain does, and gives how many inputs went.
    fn goes_on(&mut self) -> usize {
        self.hands_on(false)
    }

    /// The same, or whatever the folder says where the wait `is_over`.
    fn hands_on(&mut self, is_over: bool) -> usize {
        let waits = self.hub.hub.waits().expect("the sessions that wait");
        let mut count = 0;
        lock(&waits).reads_again();
        let waiting = lock(&waits).waiting();
        for one in waiting {
            let folder = Reported::by_a_hook(one.folder.clone());
            if !is_over && self.case.picture.reported(&folder).is_err() {
                continue;
            }
            while lock(&waits).holds(one.session) {
                let step = lock(&waits)
                    .next(one.session, 2, u64::MAX)
                    .expect("it reads");
                for input in &step {
                    let of = (one.harness.as_str(), one.session);
                    let served =
                        self.hub
                            .hub
                            .serve_waiting(of, input, None, &InOrder::new(is_over));
                    assert_eq!(status(&mut self.hub.hub, served), 200, "{RULES}");
                }
                let went: Vec<_> = step.iter().map(|input| input.stamp).collect();
                lock(&waits).went(one.session, &went).expect("it is let go");
                count += went.len();
            }
        }
        count
    }

    /// The folder answers from now on, and the drain asks for it until that is known.
    fn is_back(&self) {
        self.case.disk.turns(AWAY, None);
        // Before the clock goes on: whoever is read then took too long, and is asked again only later.
        self.case.is_at_rest();
        self.case.passes_by(AGAIN);
        self.knows(AWAY);
    }

    /// Has `folder` read, whatever the disk says of it, as the serving does before it hands a hook.
    fn reads(&self, folder: &str) {
        let folder = Reported::by_a_hook(Folder::new(folder).expect("a folder"));
        let _ = self.case.picture.reported(&folder);
        self.case.is_at_rest();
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

    /// Hands the first line of the stream of the session that Hive launched in `tree`, which names [`AWAY`].
    fn starts_to_stream(&mut self, tree: &Tree) -> Result<(), String> {
        use crate::daemon::hub::{KnownSessions, LaunchedOf};
        use hive_adapter::{Cx, Input};
        let (tested, _) = hive_claude::versions::TESTED[0];
        let declaration = hive_claude::adapter::declaration();
        let id = hive_core::id::ExternalId::from_reported(SESSION).expect("an id");
        let line = json!({
            "type": "system", "subtype": "init", "session_id": SESSION, "cwd": AWAY, "model": "claude-opus-4-1",
            "tools": [], "mcp_servers": [], "permissionMode": "default", "apiKeySource": "none",
            "claude_code_version": tested,
        });
        let line = line.to_string();
        let launches = Launch(*tree);
        let clock = hive_core::clock::SimulatedClock::new(stamp(1).at);
        let entropy = hive_core::clock::SeededEntropy::new(3);
        let observed = {
            let viewed = lock(&self.hub.hub.viewed);
            let known = KnownSessions {
                tree: &viewed.tree,
                open: &viewed.open,
                at: stamp(1).at,
                hiding: None,
                beside: None,
                launched: Some(LaunchedOf::new(&declaration.harness, Some(&launches))),
            };
            let cx = Cx::new(self.hub.hub.installation.node, &clock, &entropy, &known);
            let input = Input::new(&Source::LaunchStream, line.as_bytes());
            hive_claude::launch::stream::observe(&declaration, input, &id, &cx)
        };
        let waiting = self.hub.hub.take(&declaration.harness, observed, None);
        let kept = waiting.expect("the keeper takes the job").kept_now();
        let written = self.hub.hub.written(kept);
        self.case.is_at_rest();
        written.map_err(|not| not.to_string())
    }

    /// Hands a line of the stream of `session` that says its folder, [`AWAY`], and nothing more.
    fn streams(&mut self, session: SessionId) -> Result<(), String> {
        let folder = Folder::new(AWAY).expect("a folder");
        let workspace = folder.workspace(self.hub.hub.installation.node);
        let id = hive_core::id::ExternalId::from_reported(SESSION).expect("an id");
        let seen = hive_adapter::Seen::new(session, id, Some((folder, workspace)));
        let observed = hive_adapter::observe::Observed::default().with_seen(vec![seen]);
        let harness = hive_claude::adapter::declaration().harness;
        let waiting = self.hub.hub.take(&harness, observed, None);
        let kept = waiting.expect("the keeper takes the job").kept_now();
        let written = self.hub.hub.written(kept);
        self.case.is_at_rest();
        written.map_err(|not| not.to_string())
    }

    /// Writes that Hive launched the session in [`HERE`], into a run with an id that the launch made, and that it began there
    /// where `began` says so. It gives where the session stands.
    fn launches(&mut self, began: bool) -> Tree {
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
        let session: SessionId = id("session").parse().expect("an id");
        let agent = id("agent").parse().expect("an id");
        let tree = Tree::new(made.parse().expect("an id"), agent, session);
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
        tree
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

    /// How many inputs wait, and how many were lost.
    fn waits(&self) -> (usize, u64) {
        let waits = self.hub.hub.waits().expect("the sessions that wait");
        let waiting = lock(&waits).waiting();
        let inputs = waiting.iter().map(|one| one.inputs).sum();
        (inputs, waiting.iter().map(|one| one.lost).sum())
    }
}

fn status(hub: &mut Hub<MemoryStore>, served: Served) -> u16 {
    match served {
        Served::Waits(waiting) => hub.answer_kept(waiting.kept_now()).status,
        Served::Whole(answer) => answer.status,
        _ => 0,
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

/// The checkouts of a node of which nobody knows any.
struct NobodyKnows;

impl Checkouts for NobodyKnows {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn known_below(
        &self,
        folder: &Reported,
        since: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        self.is_known(folder, since).map_err(|unread| unread.not)?;
        Ok(None)
    }

    fn is_known(&self, folder: &Reported, _: Option<Timestamp>) -> Result<(), Unread> {
        Err(Unread::waits(folder.folder().as_str().into(), false))
    }
}

/// The checkouts of a node that holds none, and of which it knows by when a session began.
struct Says {
    /// Whether they are known for a session that began then.
    knows: fn(Option<Timestamp>) -> bool,
    /// Whether they are still once the job asks for them.
    has: bool,
    /// The beginnings for which they were asked for.
    since: Mutex<Vec<Option<Timestamp>>>,
}

impl Says {
    fn new(knows: fn(Option<Timestamp>) -> bool, has: bool) -> Arc<Self> {
        Arc::new(Self {
            knows,
            has,
            since: Mutex::default(),
        })
    }
}

impl Checkouts for Says {
    fn below(&self, _: &Folder) -> Option<Arc<dyn Declarations>> {
        None
    }

    fn policies(&self) -> Arc<dyn Policies> {
        Arc::new(NoPolicies)
    }

    fn known_below(
        &self,
        folder: &Reported,
        _: Option<Timestamp>,
    ) -> Result<Option<Arc<dyn Declarations>>, NotRead> {
        let not = || Unread::waits(folder.folder().as_str().into(), false).not;
        self.has.then_some(None).ok_or_else(not)
    }

    fn is_known(&self, folder: &Reported, since: Option<Timestamp>) -> Result<(), Unread> {
        lock(&self.since).push(since);
        let not = || Unread::waits(folder.folder().as_str().into(), false);
        (self.knows)(since).then_some(()).ok_or_else(not)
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

/// The hooks of a short session in `folder`: it starts, is asked, reads a file, answers and ends.
fn hooks(session: &str, folder: &str) -> Vec<Value> {
    let of = |name: &str, more: Value| {
        let mut hook = json!({
            "session_id": session,
            "transcript_path": format!("/home/ada/.claude/projects/shop/{session}.jsonl"),
            "cwd": folder,
            "hook_event_name": name,
        });
        let members = more.as_object().expect("an object").clone();
        hook.as_object_mut().expect("an object").extend(members);
        hook
    };
    let call = json!({
        "prompt_id": "p-1", "tool_name": "Read", "tool_use_id": "toolu_1",
        "tool_input": {"file_path": "a.txt"}, "permission_mode": "default",
    });
    let mut result = call.clone();
    result["tool_response"] = json!({"type": "text"});
    vec![
        of("SessionStart", json!({"source": "startup"})),
        of(
            "UserPromptSubmit",
            json!({"prompt": "count the pears", "prompt_id": "p-1"}),
        ),
        of("PreToolUse", call),
        of("PostToolUse", result),
        of(
            "Stop",
            json!({"prompt_id": "p-1", "stop_hook_active": false}),
        ),
        of("SessionEnd", json!({"reason": "other"})),
    ]
}

/// The hook by which the session [`SESSION`] starts in `folder`.
fn starts(folder: &str) -> Value {
    hooks(SESSION, folder).remove(0)
}

const SESSION: &str = "7b1c2d3e-0000-4000-8000-000000000001";

/// Another one, of which lines may stand in the same transcript.
const OTHER: &str = "7b1c2d3e-0000-4000-8000-000000000002";

/// A third one, of which the log holds nothing.
const THIRD: &str = "7b1c2d3e-0000-4000-8000-000000000003";

const GIVES_UP: Does = Does::GivesUp(io::ErrorKind::TimedOut);

/// What the log holds of the hooks where the folder answers from the start.
fn as_ever(hooks: &[Value]) -> Vec<String> {
    let mut node = Node::new(None);
    // The folder is read before the first hook, as a hook has it read (`listen.rs`).
    node.is_back();
    for (n, hook) in (1..).zip(hooks) {
        assert_eq!(node.posts(n, hook).status, 200);
    }
    assert_eq!(node.waits(), (0, 0), "{RULES}");
    node.log()
}

/// The folder answers after any of the hooks. In the end the log holds what it holds of a session whose folder answered
/// from the start, and nothing in it before that.
#[test]
fn a_session_that_waited_is_in_the_log_as_any_other() {
    let hooks = hooks(SESSION, AWAY);
    let expected = as_ever(&hooks);
    assert!(expected.len() > hooks.len(), "the premise");
    for answers_after in 1..=hooks.len() {
        let mut node = Node::new(Some(GIVES_UP));
        for (n, hook) in (1..).zip(&hooks) {
            let before = usize::try_from(n).expect("a small number") <= answers_after;
            assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
            if before {
                assert_eq!(node.log(), [""; 0], "{answers_after}: {RULES}");
            }
            if usize::try_from(n).expect("a small number") == answers_after {
                assert_eq!(node.waits(), (answers_after, 0), "{RULES}");
                node.is_back();
                assert_eq!(node.goes_on(), answers_after, "{RULES}");
            }
        }
        assert_eq!(node.log(), expected, "{answers_after}: {RULES}");
        assert_eq!(node.waits(), (0, 0), "{RULES}");
    }
}

/// The folder of a session answers, and a file of git in it or above it gives an error of the device. The ingest takes such a
/// file as none, and whoever waited for it would wait for good: the session is in the log at once, as where the ingest asks the disk
/// itself. Where the system gave up there, the repository may be away, and the session waits.
#[test]
fn an_error_of_the_disk_at_a_file_of_git_holds_no_session_up() {
    let hooks = hooks(SESSION, AWAY);
    let errs = BROKEN.map(Does::Errs).into_iter();
    let closed = Does::GivesUp(io::ErrorKind::PermissionDenied);
    for does in errs.chain([closed]) {
        for at in ["/work/shop/.git", "/work/.git"] {
            let case = || {
                let case = Case::with([AWAY, HERE]);
                case.disk.turns(at, Some(does));
                case
            };
            let by_itself = {
                let case = case();
                let mut hub = hub_with(3, |parts: Parts<_>, _| Hub::new(parts));
                hub.hub.resolve = case.disk.clone();
                let token = hub.token.clone();
                for (n, hook) in (1..).zip(&hooks) {
                    let (stamp, hook) = (stamp(n).text(), hook.to_string());
                    let path = format!("/hooks/{HARNESS}");
                    let answer =
                        hub.ask("POST", &path, &token, &[(STAMP, &stamp)], hook.as_bytes());
                    assert_eq!(answer.status, 200, "the premise");
                }
                hub.texts()
            };
            let mut node = Node::of(case());
            node.reads(AWAY);
            for (n, hook) in (1..).zip(&hooks) {
                assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
                assert_eq!(node.waits(), (0, 0), "{does:?} at {at}, {n}: {RULES}");
            }
            // The disk of the test is one of macOS wherever it runs, and the picture does not say so.
            let of_any = |mut texts: Vec<String>| {
                for system in ["linux", "macos", "windows"] {
                    let says = format!("\"system\":\"{system}\"");
                    texts
                        .iter_mut()
                        .for_each(|text| *text = text.replace(&says, ""));
                }
                texts.sort();
                texts
            };
            let (told, by_itself) = (of_any(node.log()), of_any(by_itself));
            assert_eq!(told, by_itself, "{does:?} at {at}: {RULES}");
        }
    }
    let mut node = Node::new(None);
    node.case.disk.turns("/work/shop/.git", Some(GIVES_UP));
    node.reads(AWAY);
    assert_eq!(node.posts(1, &hooks[0]).status, 200, "{RULES}");
    assert_eq!(node.waits(), (1, 0), "{RULES}");
}

/// The daemon stops while a session waits. For the next one it waits still, with what came before the stop, and its folder is
/// asked for with no hook that names it.
#[test]
fn a_session_waits_over_a_stop_of_the_daemon() {
    let hooks = hooks(SESSION, AWAY);
    for stops_after in 1..=hooks.len() {
        let mut node = Node::new(Some(GIVES_UP));
        for (n, hook) in (1..).zip(&hooks) {
            assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
            if usize::try_from(n).expect("a small number") == stops_after {
                node = node.starts_again(Some(GIVES_UP));
                assert_eq!(node.waits(), (stops_after, 0), "{RULES}");
            }
        }
        assert_eq!(node.log(), [""; 0], "{stops_after}: {RULES}");
        let mut node = node.starts_again(None);
        node.is_back();
        assert_eq!(node.goes_on(), hooks.len(), "{RULES}");
        assert_eq!(node.log(), as_ever(&hooks), "{stops_after}: {RULES}");
        let node = node.starts_again(None);
        assert_eq!(node.waits(), (0, 0), "nothing is handed again: {RULES}");
    }
}

/// A daemon that begins where the first three of `hooks` wait in a file that does not read, as where another program holds it. The
/// folder answers. It comes with what has the file read again.
fn with_a_file_that_does_not_read(hooks: &[Value]) -> (Node, impl FnOnce() + use<>) {
    let mut node = Node::new(Some(GIVES_UP));
    for (n, hook) in (1..).zip(&hooks[..3]) {
        node.posts(n, hook);
    }
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    let session = lock(&waits).waiting()[0].session;
    drop(waits);
    let folder = node.home.folder().join("spool").join(HARNESS).join("waits");
    let file = folder.join(format!("{session}.log"));
    let aside = node.home.folder().join("aside");
    std::fs::rename(&file, &aside).expect("it is away");
    std::fs::create_dir(&file).expect("a folder in its place");
    let (waits, lines) = Waits::open(node.home.folder(), BOUNDS);
    assert_eq!(lines.len(), 1, "{lines:?}: {RULES}");
    let node = Node::with(node.home, None, waits);
    node.is_back();
    node.knows(HERE);
    let reads = move || {
        std::fs::remove_dir(&file).expect("it is removed");
        std::fs::rename(&aside, &file).expect("it is back");
    };
    (node, reads)
}

/// What went to the log stands in the file of its session until the last input went, and the next daemon hands it once more. So its
/// stamp is known for as long, whatever time that takes.
#[test]
fn the_stamp_of_an_input_is_known_for_as_long_as_its_file_stands() {
    let hooks = hooks(SESSION, AWAY);
    let mut node = Node::new(Some(GIVES_UP));
    for (n, hook) in (1..).zip(&hooks) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
    }
    node.is_back();
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    let one = lock(&waits).waiting().remove(0);
    let inputs = lock(&waits)
        .next(one.session, 3, u64::MAX)
        .expect("they read");
    let hands = |node: &mut Node| {
        for input in &inputs {
            let of = (HARNESS, one.session);
            let served = (node.hub.hub).serve_waiting(of, input, None, &InOrder::new(false));
            assert_eq!(status(&mut node.hub.hub, served), 200, "{RULES}");
        }
        node.log()
    };
    let before = hands(&mut node);
    assert!(!before.is_empty(), "the premise");
    for _ in 0..2 * HOLD_TICKS {
        node.hub.hub.forget_takes().run();
    }
    for input in &inputs {
        let is_known = lock(&node.hub.hub.taken).holds(&input.stamp);
        assert!(is_known, "Hub::forget_takes: {RULES}");
    }
    assert_eq!(hands(&mut node), before, "Hub::forget_takes: {RULES}");
}

/// The store does not keep the first of what waited, though its job ended well, as where the disk is full. What stands behind it
/// does not go to the log before it.
#[test]
fn what_stands_behind_an_input_that_the_store_did_not_keep_is_not_taken() {
    let hooks = hooks(SESSION, AWAY);
    let mut node = Node::new(Some(GIVES_UP));
    for (n, hook) in (1..).zip(&hooks[..3]) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
    }
    node.is_back();
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    let session = lock(&waits).waiting()[0].session;
    let inputs = lock(&waits).next(session, 3, u64::MAX).expect("they read");
    let cut = Arc::new(AtomicU8::new(COMMITS));
    let cuts = Arc::clone(&cut);
    let handed = node.hub.hub.hand_over(|store| {
        let store = Arc::new(Mutex::new(store));
        Ok((Cutting { store, cut }, ()))
    });
    handed.expect("the keeper of the test takes the store");
    let mut hands = |input: &Input, step: &InOrder| {
        let hub = &mut node.hub.hub;
        let served = hub.serve_waiting((HARNESS, session), input, None, step);
        status(hub, served)
    };
    let step = InOrder::new(false);
    cuts.store(NOT_COMMITTED, Ordering::SeqCst);
    let said: Vec<_> = inputs.iter().map(|input| hands(input, &step)).collect();
    assert_eq!(said, [500; 3], "InOrder in crates/hive/src/daemon/hub.rs");
    let step = InOrder::new(false);
    let said: Vec<_> = inputs.iter().map(|input| hands(input, &step)).collect();
    assert_eq!(said, [200; 3], "{RULES}");
}

/// While the file of a session that waits does not read, nobody knows which inputs may be handed once more, and the hub forgets
/// none that it took. Once the file reads, those that stand in it are held on, and no other.
#[test]
fn no_input_is_forgotten_while_nobody_knows_which_of_them_wait() {
    let (hooks, other) = (hooks(SESSION, AWAY), hooks(OTHER, HERE));
    let (mut node, reads) = with_a_file_that_does_not_read(&hooks);
    assert_eq!(node.posts(100, &other[0]).status, 200, "{RULES}");
    let holds = |node: &mut Node| {
        for _ in 0..2 * HOLD_TICKS {
            node.hub.hub.forget_takes().run();
        }
        lock(&node.hub.hub.taken).holds(&stamp(100))
    };
    assert!(holds(&mut node), "{RULES}");
    reads();
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    lock(&waits).reads_again();
    assert!(!holds(&mut node), "{RULES}");
}

/// What is kept of a session does not read at a start. Nothing of the session goes to the log before what lies there: whoever
/// brings an input keeps it.
#[test]
fn a_session_whose_file_does_not_read_goes_on_once_it_does() {
    let (hooks, other) = (hooks(SESSION, AWAY), hooks(OTHER, HERE));
    let (mut node, reads) = with_a_file_that_does_not_read(&hooks);
    assert_eq!(node.posts(100, &other[0]).status, 200, "{RULES}");
    let before = node.log();
    let told = telemetry(&[(SESSION, "r-one")]);
    let path = format!("/telemetry/{HARNESS}/v1/logs");
    let head = [("Content-Type", "application/json")];
    assert_eq!(node.posts(4, &hooks[3]).status, 503, "{RULES}");
    assert_ne!(node.asks(&path, &head, &told).status, 200, "{RULES}");
    assert_eq!(node.log(), before, "{RULES}");
    assert!(node.hub.hub.unfiled_sessions().is_none(), "{RULES}");

    reads();
    assert_eq!(node.goes_on(), 3, "{RULES}");
    for (n, hook) in (4..).zip(&hooks[3..]) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
    }
    let unfiled = node.hub.hub.unfiled_sessions().expect("the hub can say it");
    assert_eq!(unfiled.len(), 2, "{RULES}");
    let whole: Vec<_> = node.log().split_off(before.len());
    assert_eq!(whole.len(), as_ever(&hooks).len(), "{RULES}");
}

/// The folder answers, and one more hook comes before what waited is in the log. It waits behind the others.
#[test]
fn a_hook_that_comes_before_the_others_went_waits_behind_them() {
    let hooks = hooks(SESSION, AWAY);
    let mut node = Node::new(Some(GIVES_UP));
    for (n, hook) in (1..).zip(&hooks[..3]) {
        node.posts(n, hook);
    }
    node.is_back();
    for (n, hook) in (4..).zip(&hooks[3..]) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
        assert_eq!(node.log(), [""; 0], "{RULES}");
    }
    assert_eq!(node.goes_on(), hooks.len(), "{RULES}");
    assert_eq!(node.log(), as_ever(&hooks), "{RULES}");
}

/// A rule refuses a call of a session that waits. The harness has the refusal at once, and the log holds what was decided then
/// once the folder answers. The rules may say something else by that time, and nobody asks them again.
#[test]
fn a_call_of_a_session_that_waits_is_decided_as_it_comes() {
    let home = Home::new("waiting-ruled").expect("a home");
    let (tested, _) = hive_claude::versions::TESTED[0];
    let mut hooks = hooks(SESSION, AWAY);
    hooks[2]["tool_name"] = json!("Bash");
    hooks[2]["tool_input"] = json!({"command": "make"});
    hooks.truncate(3);
    let answers = |node: &mut Node| -> Vec<String> {
        node.hub.hub.ruled_by(no_bash(&home), WITHIN);
        node.hub.hub.launched_by(Launched::with(SESSION, tested));
        let mut answers = Vec::new();
        for (n, hook) in (1..).zip(&hooks) {
            let stamp = stamp(n).text();
            let headers = [(STAMP, &*stamp), (HARNESS_VERSION, tested)];
            let answer = node.asks(&format!("/hooks/{HARNESS}"), &headers, hook);
            assert_eq!(answer.status, 200, "{RULES}");
            answers.push(String::from_utf8(answer.body.clone()).expect("a text"));
        }
        answers
    };
    let mut ever = Node::new(None);
    ever.is_back();
    let expected = answers(&mut ever);
    assert!(
        expected[2].contains("\"deny\""),
        "the premise: {expected:?}"
    );
    let decided = |texts: &[String]| {
        let is_one = |text: &&String| text.contains("\"kind\":\"rule.decided\"");
        texts.iter().filter(is_one).count()
    };
    assert_eq!(decided(&ever.log()), 1, "the premise");

    let mut node = Node::new(Some(GIVES_UP));
    assert_eq!(answers(&mut node), expected, "{RULES}");
    assert_eq!(node.log(), [""; 0], "{RULES}");
    let allows = Act::AddContext {
        text: "a word".to_owned(),
    };
    let others = one_rule(&home, "adds", Point::ToolAboutToRun, Some("Bash"), allows);
    node.hub.hub.ruled_by(others, WITHIN);
    node.is_back();
    assert_eq!(node.goes_on(), hooks.len(), "{RULES}");
    assert_eq!(node.log(), ever.log(), "{RULES}");
}

/// The body of telemetry of one request for each of these sessions, by the name of the request.
fn telemetry(of: &[(&str, &str)]) -> Value {
    let record = |(session, request): &(&str, &str)| {
        let said = [
            ("event.name", "api_request"),
            ("session.id", *session),
            ("request_id", *request),
            ("query_source", "a side request"),
            ("model", "m-1"),
            ("input_tokens", "12"),
            ("output_tokens", "12"),
            ("cache_read_tokens", "0"),
            ("cache_creation_tokens", "0"),
        ];
        let said = said.map(|(key, text)| json!({"key": key, "value": {"stringValue": text}}));
        json!({"timeUnixNano": "1893484800000000000", "attributes": said})
    };
    let records: Vec<_> = of.iter().map(record).collect();
    json!({"resourceLogs": [{"scopeLogs": [{"logRecords": records}]}]})
}

/// A status line and telemetry wait with their session. One body of telemetry may tell of more than one: what it says of the
/// other goes to the log at once, and what it says of this one alone is left of it. Telemetry has no stamp. The clock of the
/// daemon stands before the hooks here, as one that was set back, and the hook that names the folder opens the run all the same.
#[test]
fn a_status_line_and_telemetry_wait_with_their_session() {
    let tells = |node: &mut Node| {
        node.knows(HERE);
        assert_eq!(node.posts(1, &hooks(OTHER, HERE)[0]).status, 200);
        assert_eq!(node.posts(2, &hooks(SESSION, AWAY)[0]).status, 200);
        let status = json!({"profile": null, "status": {
            "session_id": SESSION, "cwd": AWAY, "version": "2.1.300", "model": {"id": "m-1"},
        }});
        let stamp = stamp(3).text();
        let path = format!("/statusline/{HARNESS}");
        let answer = node.asks(&path, &[(STAMP, &stamp)], &status);
        assert!(answer.status < 300, "{}: {RULES}", answer.status);
        let body = telemetry(&[(OTHER, "r-other"), (SESSION, "r-one")]);
        let path = format!("/telemetry/{HARNESS}/v1/logs");
        let head = [("Content-Type", "application/json")];
        let answer = node.asks(&path, &head, &body);
        assert_eq!(answer.status, 200, "{RULES}");
    };
    // What telemetry says has no stamp, so its events get their ids as they are written.
    let log = |node: &Node| -> Vec<String> {
        let mut texts: Vec<_> = (node.log().iter())
            .map(|text| {
                let mut event: Value = serde_json::from_str(text).expect("an event");
                event.as_object_mut().expect("an object").remove("id");
                event.to_string()
            })
            .collect();
        texts.sort();
        texts
    };
    let hold = |node: &Node, word: &str| log(node).iter().filter(|one| one.contains(word)).count();
    let mut ever = Node::new(None);
    ever.is_back();
    tells(&mut ever);
    let reads = "session.status_read";
    let all = [
        hold(&ever, "r-other"),
        hold(&ever, "r-one"),
        hold(&ever, reads),
    ];
    assert_eq!(all, [1, 1, 1], "the premise");

    let mut node = Node::new(Some(GIVES_UP));
    tells(&mut node);
    let some = [
        hold(&node, "r-other"),
        hold(&node, "r-one"),
        hold(&node, reads),
    ];
    assert_eq!(some, [1, 0, 0], "{RULES}");
    assert_eq!(node.waits(), (3, 0), "{RULES}");
    node.is_back();
    assert_eq!(node.goes_on(), 3, "{RULES}");
    assert_eq!(log(&node), log(&ever), "{RULES}");
}

/// One body of telemetry tells of two sessions that both wait. It waits with each, and once the folder of the one answers
/// nothing of the other goes to the log: that would open its run with no folder.
#[test]
fn telemetry_of_two_sessions_that_wait_goes_with_each() {
    let mut node = Node::new(Some(GIVES_UP));
    node.case.disk.turns(HERE, Some(GIVES_UP));
    assert_eq!(node.posts(1, &hooks(SESSION, AWAY)[0]).status, 200);
    assert_eq!(node.posts(2, &hooks(OTHER, HERE)[0]).status, 200);
    let body = telemetry(&[(OTHER, "r-other"), (SESSION, "r-one")]);
    let path = format!("/telemetry/{HARNESS}/v1/logs");
    let head = [("Content-Type", "application/json")];
    assert_eq!(node.asks(&path, &head, &body).status, 200, "{RULES}");
    assert_eq!(node.waits(), (4, 0), "{RULES}");
    let hold = |node: &Node| {
        let log = node.log();
        let of = |word: &str| log.iter().filter(|text| text.contains(word)).count();
        (of("r-other"), of("r-one"), of("run.started"))
    };
    node.is_back();
    assert_eq!(node.goes_on(), 2, "{RULES}");
    assert_eq!(hold(&node), (0, 1, 1), "{RULES}");
    node.case.disk.turns(HERE, None);
    node.case.passes_by(AGAIN);
    node.knows(HERE);
    assert_eq!(node.goes_on(), 2, "{RULES}");
    assert_eq!(hold(&node), (1, 1, 2), "{RULES}");
}

/// While a session waits, another one is served as ever, and its log is the same.
#[test]
fn a_session_that_waits_holds_up_no_other() {
    let (away, here) = (hooks(SESSION, AWAY), hooks(OTHER, HERE));
    let mut node = Node::new(Some(GIVES_UP));
    let mut alone = Node::new(None);
    for node in [&node, &alone] {
        node.knows(HERE);
    }
    for (n, (away, here)) in (1..).zip(away.iter().zip(&here)) {
        assert_eq!(node.posts(2 * n, away).status, 200, "{RULES}");
        assert_eq!(node.posts(2 * n + 1, here).status, 200, "{RULES}");
        assert_eq!(alone.posts(2 * n + 1, here).status, 200);
    }
    assert_eq!(node.log(), alone.log(), "{RULES}");
    assert_eq!(node.waits(), (away.len(), 0), "{RULES}");
}

/// The shim that got no answer in time brings its hook again, before what waited is in the log and after.
#[test]
fn a_hook_that_comes_again_is_in_the_log_once() {
    let hooks = hooks(SESSION, AWAY);
    let mut node = Node::new(Some(GIVES_UP));
    for _ in 0..2 {
        for (n, hook) in (1..).zip(&hooks) {
            assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
        }
    }
    assert_eq!(node.waits(), (hooks.len(), 0), "{RULES}");
    node.is_back();
    node.goes_on();
    for (n, hook) in (1..).zip(&hooks) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
    }
    assert_eq!(node.log(), as_ever(&hooks), "{RULES}");
}

/// A session of the log whose folder is away later goes on as ever. Only the record of a folder that nobody knows is left
/// for later.
#[test]
fn a_session_that_the_log_holds_waits_for_nothing() {
    let mut hooks = hooks(SESSION, HERE);
    for hook in &mut hooks[2..] {
        hook["cwd"] = json!(AWAY);
    }
    let mut node = Node::new(Some(GIVES_UP));
    node.knows(HERE);
    for (n, hook) in (1..).zip(&hooks) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
    }
    assert_eq!(node.waits(), (0, 0), "{RULES}");
    let of = |kind: &str| {
        let kinds = node.hub.texts().into_iter();
        let is_of = |text: &String| text.contains(&format!("\"kind\":\"{kind}\""));
        kinds.filter(is_of).count()
    };
    assert_eq!(
        (of("session.started"), of("session.ended")),
        (1, 1),
        "{RULES}"
    );
    let recorded: Vec<_> = (node.hub.texts().into_iter())
        .filter(|text| text.contains("workspace.recorded"))
        .collect();
    assert_eq!(recorded.len(), 1, "{recorded:?}: {RULES}");
    assert!(recorded[0].contains(HERE), "{RULES}");
}

/// Something else may stand in a folder than when the last hook came from there, as after somebody made a checkout of it. Each
/// hook has it read before its job, so a session is filed by what stands there as it begins.
#[test]
fn each_hook_has_its_folder_read_before_its_job() {
    let now = "/work/now";
    let node = Node::new(None);
    let folder = Reported::by_a_hook(Folder::new(now).expect("a folder"));
    let hook = |session| hooks(session, now)[0].clone();
    // The status line comes in the envelope of the command that posts it. A hook may have a member of that name too.
    let status = json!({"profile": null, "status": hook(SESSION)});
    let mut with_a_status = hook(OTHER);
    with_a_status["status"] = json!("completed");
    for (input, stands) in [
        (hook(OTHER), AWAY),
        (hook(SESSION), HERE),
        (status, AWAY),
        (with_a_status, HERE),
    ] {
        node.case.disk.leads(now, stands);
        node.hub.hub.doors().looks(input.to_string().as_bytes());
        let known = node.case.picture.reported(&folder).expect(RULES);
        let lies = known.given.resolved.expect("it is there");
        assert_eq!(lies.as_str(), stands, "{RULES}");
    }
}

/// A hook that lay in the spool comes behind later ones. The oldest input opens the run, so the session waits for the folder
/// of that one, wherever it went from there.
#[test]
fn a_session_waits_for_the_folder_of_its_oldest_input() {
    let start = &hooks(SESSION, AWAY)[0];
    let prompt = &hooks(SESSION, HERE)[1];
    let mut node = Node::new(Some(GIVES_UP));
    node.case.disk.turns(HERE, Some(GIVES_UP));
    let waits_for = |node: &Node| {
        let waits = node.hub.hub.waits().expect("the sessions that wait");
        let waiting = lock(&waits).waiting();
        assert_eq!(waiting.len(), 1, "{RULES}");
        waiting[0].folder.as_str().to_owned()
    };
    assert_eq!(node.posts(2, prompt).status, 200, "{RULES}");
    assert_eq!(waits_for(&node), HERE, "{RULES}");
    // What the shim left in the spool goes before it, by its stamp.
    assert_eq!(node.spools(1, start).status, 200, "{RULES}");
    assert_eq!(waits_for(&node), AWAY, "{RULES}");

    node.case.disk.turns(HERE, None);
    node.case.passes_by(AGAIN);
    node.knows(HERE);
    assert_eq!(node.goes_on(), 0, "the oldest waits still: {RULES}");
    node.is_back();
    assert_eq!(node.goes_on(), 2, "{RULES}");

    let mut ever = Node::new(None);
    ever.knows(AWAY);
    ever.knows(HERE);
    assert_eq!(ever.posts(1, start).status, 200);
    assert_eq!(ever.posts(2, prompt).status, 200);
    assert_eq!(node.log(), ever.log(), "{RULES}");
}

/// The checkouts whose unfiled sessions still need them are kept by the word of the hub. One that waits is such a session, with
/// its folder as it came, from its first input until all of it is in the log, also where its end waits too.
#[test]
fn a_session_that_waits_is_one_without_a_project() {
    let away = hooks(SESSION, AWAY);
    let mut node = Node::new(Some(GIVES_UP));
    // The hub says nothing of its sessions before its log holds something.
    node.knows(HERE);
    assert_eq!(node.posts(100, &hooks(OTHER, HERE)[0]).status, 200);
    let of_the_hub = |node: &Node| -> Vec<_> {
        let unfiled = node.hub.hub.unfiled_sessions().expect("the hub can say it");
        let folders = unfiled.into_iter().map(|one| {
            let folders = one.folders.expect("it is known");
            // A folder as the log holds it has the slashes of the system.
            let folders: Vec<_> = (folders.iter())
                .map(|one| one.as_str().replace('\\', "/"))
                .collect();
            (folders, one.began, one.ended)
        });
        folders.filter(|(folders, ..)| folders == &[AWAY]).collect()
    };
    for (n, hook) in (1..).zip(&away) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
        let waits = (vec![AWAY.to_owned()], stamp(1).at, None);
        assert_eq!(of_the_hub(&node), [waits], "after {n}: {RULES}");
    }
    node.is_back();
    node.goes_on();
    let [(folders, _, ended)] = &of_the_hub(&node)[..] else {
        panic!("it is one session: {RULES}");
    };
    assert_eq!(folders, &[AWAY], "{RULES}");
    assert!(ended.is_some(), "the log holds its end: {RULES}");
}

/// The transcript of a session that waits is left, also once its folder answers, until what waits is in the log: taken before the
/// hooks, its lines would open the run.
#[test]
fn a_transcript_is_left_for_as_long_as_its_session_waits() {
    let mut node = Node::new(Some(GIVES_UP));
    node.posts(1, &hooks(SESSION, AWAY)[0]);
    let is_taken = |node: &mut Node| {
        let is_taken = node.imports();
        node.case.is_at_rest();
        is_taken
    };
    for _ in 0..3 {
        assert!(!is_taken(&mut node), "{RULES}");
        assert_eq!(node.log(), [""; 0], "{RULES}");
    }
    node.is_back();
    assert!(!is_taken(&mut node), "not before the session: {RULES}");
    node.goes_on();
    assert!(is_taken(&mut node), "{RULES}");
}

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
        assert_eq!(node.posts(1, &hooks(SESSION, HERE)[0]).status, 200);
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

/// One folder hangs. Beside it many files are taken one after the other, each by a look of the importer that follows at once, and
/// none of these comes to the file that rests. It is not forgotten by them, however many they are.
#[test]
fn looks_that_follow_at_once_let_no_file_be_forgotten() {
    let mut node = Node::new(Some(Does::Hangs));
    let own = format!("{}\n", Node::line_in(AWAY)).into_bytes();
    let other = format!("{}\n", Node::line_of(OTHER, HERE)).into_bytes();
    assert!(!node.imports(), "{RULES}");
    assert!(!node.imports_lines(&other), "{RULES}");
    node.case.is_back(HERE);
    let leaving = node.hub.hub.leaving().expect("the hub has a picture");
    for _ in 0..3 * FORGOTTEN_AFTER {
        leaving.leaves(&other);
        looks(&mut node, 1);
        assert!(leaving.takes_soon(Duration::ZERO), "{RULES}");
    }
    assert!(leaving.leaves(&own), "it is known still: {RULES}");
    // The first of these follows at once.
    looks(&mut node, 1 + FORGOTTEN_AFTER);
    assert!(!leaving.leaves(&own), "its file is gone: {RULES}");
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
            checkouts: None,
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

/// A daemon in `home` whose store breaks where `breaks` says so.
fn breaking(home: &Home, case: &Case, breaks: &Breaks) -> Hub<Breaking> {
    let over = |store| Breaking {
        store,
        breaks: Arc::clone(breaks),
        wrote: Vec::new(),
    };
    let mut hub = hub_over(3, over, |parts, _| Hub::new(parts)).hub;
    let (waits, lines) = Waits::open(home.folder(), BOUNDS);
    assert_eq!(lines, [""; 0], "{RULES}");
    hub.go_by(&case.picture, waits);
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
            let home = Home::new("waiting-breaks").expect("a home");
            let mut hub = breaking(&home, &case, &breaks);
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
        let home = Home::new("waiting-breaks").expect("a home");
        let mut hub = breaking(&home, &case, &breaks);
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
    node.hub.hub.watch_checkouts(Arc::new(NobodyKnows));
    node.case.disk.turns(AWAY, None);
    node.case.is_back(AWAY);
    assert_eq!(node.case.picture.silent().len(), 0, "the premise");
    assert!(!node.leaves(&lines), "nor for a checkout there: {RULES}");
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
    node.hub.hub.watch_checkouts(Arc::new(NobodyKnows));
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
        assert_eq!(node.posts(1, &hooks(SESSION, HERE)[0]).status, 200);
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
            checkouts: None,
            node: hub.installation.node,
            runs: &runs,
        };
        let mut seen = [seen_in(AWAY, of.node)];
        goes_on(&mut seen, &of);
        assert_eq!(seen[0].folder.is_some(), stays, "{RULES}");
    }
}

/// The checkouts of a session were known as its job began, and nobody knows them any more once it opens the run. The store takes back
/// what the job wrote, as the run would have no project for good.
#[test]
fn no_run_is_opened_by_checkouts_that_nobody_knows_any_more() {
    let mut node = Node::new(None);
    node.knows(HERE);
    node.hub.hub.watch_checkouts(Says::new(|_| true, false));
    let before = node.log();
    let answer = node.posts(1, &starts(HERE));
    assert_eq!(node.log(), before, "{}: {RULES}", answer.status);
    // The shim sets it aside then, and it comes again.
    assert_eq!(answer.status, 500, "{RULES}");
}

/// A hook says by its stamp when its session began. What is known of the checkouts from before that does not count, so it waits.
#[test]
fn a_session_begins_with_the_stamp_of_its_hook() {
    let mut node = Node::new(None);
    node.knows(HERE);
    let checkouts = Says::new(|since| since.is_none(), true);
    node.hub.hub.watch_checkouts(Arc::clone(&checkouts) as _);
    assert_eq!(node.posts(1, &starts(HERE)).status, 200, "{RULES}");
    assert_eq!(node.waits().0, 1, "{RULES}");
    let since = lock(&checkouts.since).clone();
    assert!(since.contains(&Some(stamp(1).at)), "{since:?}: {RULES}");
}

/// Two sessions of one input begin in one folder. What was read before the later one counts for neither.
#[test]
fn of_two_sessions_that_begin_in_one_folder_the_later_one_counts() {
    let node = Node::new(None);
    let hub = &node.hub.hub;
    let viewed = lock(&hub.viewed);
    let here = hub.installation.node;
    let other: SessionId = "019af463-8f9b-7007-8203-040506070810"
        .parse()
        .expect("an id");
    let first = seen_in(HERE, here);
    let mut second = first.clone();
    second.session = other;
    let since = |session| Some(stamp(if session == other { 2 } else { 1 }).at);
    for seen in [[first.clone(), second.clone()], [second, first]] {
        let through = hub.through();
        let of = Of {
            tree: &viewed.tree,
            through: &through,
            checkouts: None,
            node: here,
            runs: &Runs::new(),
        };
        of.begin(&seen, since);
        let folder = Folder::new(HERE).expect("a folder");
        assert_eq!(through.began(&folder), Some(stamp(2).at), "{RULES}");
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
            checkouts: None,
            node: here,
            runs: &Runs::new(),
        };
        let part = InItsJob::new(folders.clone());
        let left = part.leaves(b"", &mut [seen], &of).is_err();
        assert_eq!(left, is_left, "{at}: {RULES}");
    }
}

/// The run of a session that Hive launched has an id of the launch. The log holds it, so neither the hooks of the session nor the
/// first line of its stream wait for a folder that gives no answer, and none is refused where nobody asked for the folder yet.
/// Nor do they wait for its checkouts.
#[test]
fn a_launched_session_waits_for_nothing() {
    for does in [None, Some(GIVES_UP)] {
        for streams_first in [true, false] {
            let mut node = Node::new(does);
            node.hub.hub.watch_checkouts(Arc::new(NobodyKnows));
            let tree = node.launches(true);
            let before = node.log().len();
            let case = format!("{does:?}, its stream first: {streams_first}: {RULES}");
            if streams_first {
                let taken = node.starts_to_stream(&tree);
                assert!(taken.is_ok(), "{case}: {taken:?}");
            }
            for (n, hook) in (2..).zip(&hooks(SESSION, AWAY)[1..]) {
                assert_eq!(node.posts(n, hook).status, 200, "{case}");
                assert_eq!(node.waits(), (0, 0), "{case}");
            }
            let taken = node.starts_to_stream(&tree);
            assert!(taken.is_ok(), "{case}: {taken:?}");
            let log = node.log();
            assert!(
                log.len() > before && log.iter().any(|text| text.contains("session.ended")),
                "{case}"
            );
        }
    }
}

/// Hive started the harness, and the first line of its stream names its folder. The launch opened the run, so nothing of the
/// stream waits and nothing of it is refused. The folder is recorded once somebody knows it.
#[test]
fn the_stream_of_a_launched_session_waits_for_nothing() {
    let mut node = Node::new(Some(GIVES_UP));
    node.knows(HERE);
    assert_eq!(node.posts(1, &hooks(SESSION, HERE)[0]).status, 200);
    let mut texts = node.log().into_iter();
    let started = texts.find(|text| text.contains("\"kind\":\"session.started\""));
    let started: Value = serde_json::from_str(&started.expect("it started")).expect("JSON");
    let session = started["session"].as_str().expect("a session").parse();
    let session: SessionId = session.expect("an id");
    let takes = |node: &mut Node| node.streams(session).expect(RULES);
    takes(&mut node);
    assert_eq!(
        (node.records_of_away(), node.waits()),
        (0, (0, 0)),
        "{RULES}"
    );
    node.is_back();
    takes(&mut node);
    assert_eq!(node.records_of_away(), 1, "{RULES}");
}

/// What has no room is lost and counted, the harness is answered all the same, and the rest goes to the log.
#[test]
fn what_has_no_room_is_lost_and_the_rest_is_not() {
    let hooks = hooks(SESSION, AWAY);
    let bounds = Bounds {
        of_one: 1_500,
        of_all: 1_500,
    };
    let mut node = Node::within(Some(GIVES_UP), bounds);
    for (n, hook) in (1..).zip(&hooks) {
        assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
    }
    let (inputs, lost) = node.waits();
    assert!(inputs > 0 && lost > 0, "the premise: {inputs} and {lost}");
    assert_eq!(
        inputs + usize::try_from(lost).expect("a small number"),
        hooks.len(),
        "{RULES}"
    );
    node.is_back();
    assert_eq!(node.goes_on(), inputs, "{RULES}");
    assert_eq!(node.log(), as_ever(&hooks[..inputs]), "{RULES}");
}

/// The folder of a session is a link, and nothing is where that leads or its disk is broken. More comes of the session than one may
/// keep: its wait is over by that and nothing is lost. The log says of it what it says of one whose folder is gone. Where the folder gives no answer, a wait
/// that is over changes nothing.
#[test]
fn a_session_whose_folder_is_nowhere_loses_nothing_past_the_bound() {
    let hooks = hooks(SESSION, AWAY);
    let small = Bounds {
        of_one: 1_000,
        of_all: 10_000,
    };
    let of_one_that_is_gone = {
        let mut node = Node::new(Some(Does::GivesUp(io::ErrorKind::NotFound)));
        node.reads(AWAY);
        for (n, hook) in (1..).zip(&hooks) {
            assert_eq!(node.posts(n, hook).status, 200, "{RULES}");
        }
        assert_eq!(node.waits(), (0, 0), "the premise");
        node.log()
    };
    let kept = "/Volumes/Kept/shop";
    let errs = BROKEN.map(Does::Errs).into_iter();
    for does in errs.chain([Does::GivesUp(io::ErrorKind::NotFound)]) {
        let mut node = Node::within(None, small);
        node.case.disk.leads(AWAY, kept);
        node.case.disk.turns(kept, Some(does));
        node.reads(AWAY);
        for (n, hook) in (1..).zip(&hooks) {
            assert_eq!(node.posts(n, hook).status, 200, "{does:?}: {RULES}");
        }
        assert_eq!(node.waits(), (hooks.len(), 0), "{does:?}: {RULES}");
        let waits = node.hub.hub.waits().expect("the sessions that wait");
        let one = lock(&waits).waiting().remove(0);
        assert!(lock(&waits).is_over(one.session, one.since), "{RULES}");
        assert_eq!(node.hands_on(true), hooks.len(), "{does:?}: {RULES}");
        assert_eq!(node.log(), of_one_that_is_gone, "{does:?}: {RULES}");
        node.case.follows_for_the_search(AWAY);
    }

    let mut node = Node::new(Some(GIVES_UP));
    node.posts(1, &hooks[0]);
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    let one = lock(&waits).waiting().remove(0);
    let step = lock(&waits).next(one.session, 1, u64::MAX);
    let of = (HARNESS, one.session);
    let input = &step.expect("it reads")[0];
    let served = node
        .hub
        .hub
        .serve_waiting(of, input, None, &InOrder::new(true));
    assert_eq!(status(&mut node.hub.hub, served), 500, "{RULES}");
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

/// The person hears of each session that waits, of the one that waits longest first, until it is in the log. No list shows it
/// before that.
#[test]
fn the_installation_names_the_sessions_that_wait() {
    let bounds = Bounds {
        of_one: 1_500,
        of_all: 3_000,
    };
    let mut node = Node::within(Some(GIVES_UP), bounds);
    node.has_a_vault();
    assert_eq!(node.told(), None, "{RULES}");
    let (first, second) = (hooks(OTHER, AWAY), hooks(SESSION, AWAY));
    node.posts(1, &first[0]);
    for (n, hook) in (2..).zip(&second) {
        node.posts(n, hook);
    }
    let (kept, lost) = node.waits();
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    let waiting = lock(&waits).waiting();
    drop(waits);
    let of = |at: usize, n: i64, (kept, lost): (usize, u64)| SessionThatWaits {
        session: waiting[at].session,
        harness: HARNESS.to_owned().try_into().expect("a name"),
        folder: Some(Folder::new(AWAY).expect("a folder")),
        since: stamp(n).at,
        kept: u32::try_from(kept).expect("a small number"),
        lost: (lost > 0).then(|| u32::try_from(lost).expect("a small number")),
    };
    assert!(lost > 0, "the premise");
    let both = SessionsThatWait {
        count: 2,
        first: vec![of(0, 1, (1, 0)), of(1, 2, (kept - 1, lost))],
    };
    assert_eq!(node.told(), Some(both), "{RULES}");
    node.is_back();
    node.goes_on();
    assert_eq!(node.told(), None, "{RULES}");
}

/// A folder is named to the person where the sanitizer passes its name. One that holds a value of the vault or looks like a
/// secret is not, also where the vault came to hold it after the session began to wait, and none is while nobody can say it. The
/// session is told of all the same. What looks like a secret in a hook is read as no folder, so that one waits only where its
/// pattern came later.
#[test]
fn a_folder_that_waits_is_named_where_the_sanitizer_passes_it() {
    let looks_like_a_token = format!("ghp_{}", "aB3dE6".repeat(6));
    // Nobody takes so many layers off a name, so it is not searched to its end.
    let in_layers = format!("%{}", "25".repeat(24));
    // Whether a vault stands before the hook and after it.
    let cases = [
        ("till", [true, true], true),
        ("till", [false, true], true),
        ("till", [false, false], false),
        (VALUE, [true, true], false),
        (VALUE, [false, true], false),
        (&looks_like_a_token, [false, true], false),
        (&in_layers, [false, true], false),
    ];
    for (name, [before, after], is_named) in cases {
        let folder = format!("{AWAY}/{name}");
        let mut node = Node::new(Some(GIVES_UP));
        node.case.disk.turns(&folder, Some(GIVES_UP));
        if before {
            node.has_a_vault();
        }
        node.posts(1, &hooks(SESSION, &folder)[0]);
        if after && !before {
            node.has_a_vault();
        }
        let told = node.told();
        let told = told.unwrap_or_else(|| panic!("the session waits, {before}, {after}"));
        assert_eq!((told.count, told.first.len()), (1, 1), "{RULES}");
        let named = told.first[0].folder.as_ref().map(Folder::as_str);
        assert_eq!(named, is_named.then_some(&*folder), "{RULES}");
    }
}

/// While the vault gives no values, and while one that changed is not read yet, nobody can say of a name that it holds none of
/// them. So no folder is named then, and the session is told of all the same.
#[test]
fn no_folder_is_named_while_nobody_knows_the_values_of_the_vault() {
    let mut node = Node::new(Some(GIVES_UP));
    let (sanitizer, vault, _) = guarding();
    node.is_guarded_by(sanitizer.clone());
    node.posts(1, &hooks(SESSION, AWAY)[0]);
    let mut named = || {
        let told = node.told().expect("the session waits");
        assert_eq!((told.count, told.first.len()), (1, 1), "{RULES}");
        told.first[0].folder.is_some()
    };
    assert!(named(), "the premise");
    vault.closes(Some("the store of the system is locked"));
    vault.guards(&[(HANDLE, VALUE)]);
    assert!(!named(), "it changed and is not read yet: {RULES}");
    sanitizer.ready();
    assert!(!named(), "it is closed: {RULES}");
    vault.closes(None);
    vault.guards(&[(HANDLE, VALUE)]);
    sanitizer.ready();
    assert!(named(), "{RULES}");
}

/// The person asks often, and under the lock of the hub. So the files of the vault are looked at once for all the names and for
/// whether the sanitizer is closed.
#[test]
fn the_vault_is_looked_at_once_for_all_the_folders() {
    let looks = Arc::new(AtomicUsize::new(0));
    let vault = Arc::new(Told::default());
    vault.guards(&[(HANDLE, VALUE)]);
    let looked = Looked {
        vault,
        looks: Arc::clone(&looks),
    };
    let mut node = Node::new(Some(GIVES_UP));
    let clock = node.case.own_clock();
    node.is_guarded_by(HomeSanitizer::over(Box::new(looked), Arc::new(clock)));
    let mut of_one_question = |waiting: usize| {
        let before = looks.load(Ordering::SeqCst);
        let told = node.told().map_or(0, |told| {
            assert!(told.first.iter().all(|one| one.folder.is_some()), "{RULES}");
            told.first.len()
        });
        let after = looks.load(Ordering::SeqCst);
        assert_eq!(told, waiting, "the premise");
        for n in told..told + 3 {
            let session = format!("7b1c2d3e-0000-4000-8000-{n:012}");
            let n = i64::try_from(n).expect("a small number");
            node.posts(n + 1, &hooks(&session, AWAY)[0]);
        }
        after - before
    };
    assert_eq!([0, 3, 6].map(&mut of_one_question), [1; 3], "{RULES}");
    // That look is taken before the lock of the hub. A disk that hangs would hold up every hook under it.
    let before = looks.load(Ordering::SeqCst);
    let token = node.hub.token.clone();
    let answer = node.hub.ask("GET", "/v1/installation", &token, &[], b"");
    assert_eq!(answer.status, 200);
    assert_eq!(looks.load(Ordering::SeqCst), before, "{RULES}");
}

/// The first input of a session has no room, and one behind it does. The person is told since when the session waits, and not
/// since when something of it is kept. The order goes by the same time.
#[test]
fn a_session_waits_since_its_first_input_also_where_that_one_is_lost() {
    let bounds = Bounds {
        of_one: 1_500,
        of_all: 3_000,
    };
    let mut node = Node::within(Some(GIVES_UP), bounds);
    let mut start = hooks(SESSION, AWAY).swap_remove(0);
    let small = start.clone();
    start["more"] = "a".repeat(2_000).into();
    node.posts(1, &start);
    node.posts(2, &hooks(OTHER, AWAY)[0]);
    node.posts(3, &small);
    let told = node.told().expect("both wait");
    let told = told.first.iter().map(|one| (one.since, one.kept, one.lost));
    let expected = [(stamp(1).at, 1, Some(1)), (stamp(2).at, 1, None)];
    assert_eq!(told.collect::<Vec<_>>(), expected, "{RULES}");
}

/// The list has a bound and the count has none. A session whose file does not read is counted, since it waits, and nobody
/// knows more of it.
#[test]
fn every_session_that_waits_is_counted() {
    let mut node = Node::new(Some(GIVES_UP));
    let count = WAIT_MOST + 2;
    for n in 0..count {
        let session = format!("7b1c2d3e-0000-4000-8000-{n:012}");
        let n = i64::try_from(n).expect("a small number");
        node.posts(n + 1, &hooks(&session, AWAY)[0]);
    }
    let waits = node.hub.hub.waits().expect("the sessions that wait");
    let last = lock(&waits).waiting()[0].session;
    drop(waits);
    let folder = node.home.folder().join("spool").join(HARNESS).join("waits");
    let file = folder.join(format!("{last}.log"));
    std::fs::remove_file(&file).expect("it is removed");
    std::fs::create_dir(&file).expect("a folder in its place");
    let (waits, _) = Waits::open(node.home.folder(), BOUNDS);
    let mut node = Node::with(node.home, Some(GIVES_UP), waits);
    let told = node.told().expect("some wait");
    let counted = (told.count as usize, told.first.len());
    assert_eq!(counted, (count, WAIT_MOST), "{RULES}");
    assert!(told.first.iter().all(|one| one.session != last), "{RULES}");
}
