//! A terminal that was opened beside a process of Hive and closed again (`hub/runs_on.rs`): the end that it told is
//! taken back once, after a second look at the process that runs on, and never for a process that is ending, for a
//! stop, or while the person is in the session. What the process asked meanwhile is given its answer then.

use hive_core::event::session::Resumed;
use hive_core::spine::EndCause;
use serde_json::json;

use super::served::{get, send};
use super::*;
use crate::daemon::hub::runs_on::{AGAIN_MS, Found, RunsOn};
use crate::daemon::launched::keeper::Record;

/// A part that holds the one session of the case, with the process of it that runs, and how often it was asked for that.
pub(crate) struct Part {
    pub(super) tree: Tree,
    pub(crate) holds: AtomicBool,
    pub(crate) runs: Mutex<Option<Record>>,
    pub(crate) asked: AtomicU64,
}

impl Launches for Part {
    fn version(&self, harness: &str, session: &str) -> Option<HarnessVersion> {
        let (tested, _) = hive_claude::versions::TESTED[0];
        ((harness, session) == ("claude-code", "s1"))
            .then(|| HarnessVersion::from_reported(tested).expect("a version"))
    }

    fn tree(&self, harness: &str, session: &str) -> Option<Tree> {
        self.version(harness, session).map(|_| self.tree)
    }

    fn held(&self) -> Option<BTreeSet<SessionId>> {
        let holds = self.holds.load(Ordering::SeqCst);
        Some(holds.then_some(self.tree.session).into_iter().collect())
    }

    fn runs(&self, sessions: &BTreeSet<SessionId>) -> BTreeMap<SessionId, Record> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let runs = *self.runs.lock().expect("the process of the test");
        (sessions.iter().copied())
            .filter(|session| *session == self.tree.session)
            .filter_map(|session| Some((session, runs?)))
            .collect()
    }
}

/// The process of Hive that runs the session.
pub(super) const PROCESS: Record = Record {
    harness: 4321,
    start: Some(17),
    keeper_start: Some(16),
    boot: None,
};

/// A hub over a session whose process is one of Hive, which runs.
pub(crate) struct Case {
    pub(crate) hubbed: Hubbed,
    pub(crate) clock: Arc<SimulatedClock>,
    pub(crate) part: Arc<Part>,
    /// The seed of the last hook.
    seed: u8,
    /// What the last look found.
    found: Found,
}

impl Case {
    /// A session that Hive launched.
    pub(crate) fn launched() -> Self {
        Self::of(|case| {
            let started = of_kind(&case.hubbed, "session.started").remove(0);
            launch_of(&started, case.clock.now())
        })
    }

    /// A session that the person started and closed, and with which Hive goes on at their word. The hook of Hive's
    /// process says that it took the session up.
    pub(crate) fn new() -> Self {
        let mut case = Self::of(|case| {
            case.ends();
            let goes_on = Data::SessionResumed(Resumed {
                rotation: None,
                placement: None,
            });
            case.by_hive(true, goes_on)
        });
        case.opens();
        case
    }

    /// The session of the case, where the log takes `by_hive`, by which its process is one of Hive.
    fn of(by_hive: impl FnOnce(&mut Self) -> String) -> Self {
        let adapter = Arc::new(ClaudeCode::observing());
        let (mut hubbed, clock) = hubbed_of(adapter, true, Some(Arc::new(Clean)));
        post(&mut hubbed, 0, 1, "SessionStart", r#","source":"startup""#);
        let started = of_kind(&hubbed, "session.started").remove(0);
        let read = |what: &str| started[what].clone();
        let tree = Tree::new(
            serde_json::from_value(read("run")).expect("a run"),
            serde_json::from_value(read("agent")).expect("an agent"),
            serde_json::from_value(read("session")).expect("a session"),
        );
        let part = Arc::new(Part {
            tree,
            holds: AtomicBool::new(true),
            runs: Mutex::new(Some(PROCESS)),
            asked: AtomicU64::new(0),
        });
        let launches = Arc::clone(&part) as Arc<dyn Launches>;
        hubbed.hub.launched_by(launches);
        let mut case = Self {
            hubbed,
            clock,
            part,
            seed: 1,
            found: Found::default(),
        };
        let text = by_hive(&mut case);
        case.hubbed.hub.grow(vec![text]).expect("the log grows");
        case
    }

    /// The hook `point` of a harness in the session, a second later.
    fn hook(&mut self, point: &str, more: &str) {
        self.hook_by(None, point, more);
    }

    /// The same of the harness `process`, where the hook names it.
    pub(super) fn hook_by(&mut self, process: Option<u32>, point: &str, more: &str) {
        self.clock.advance(ms(1_000));
        self.seed += 1;
        // A harness that was not prompted names no prompt at its start and its end.
        let prompt = if point.starts_with("Session") {
            ""
        } else {
            r#","prompt_id":"p1""#
        };
        let input = format!(
            r#"{{"hook_event_name":"{point}","session_id":"s1","cwd":"/work/shop"{prompt}{more}}}"#
        );
        let seed = format!("{:02x}", self.seed).repeat(16);
        let stamp = format!("{}.{seed}", self.clock.now().unix_millis());
        let (token, path) = (self.hubbed.token.clone(), "/hooks/claude-code");
        let process = process.map(|id| id.to_string());
        let mut headers = vec![(STAMP, stamp.as_str())];
        headers.extend(process.as_deref().map(|id| (HARNESS_PROCESS, id)));
        let answer = (self.hubbed).ask("POST", path, &token, &headers, input.as_bytes());
        assert_eq!(answer.status, 200, "{input}");
    }

    /// The person opens the session in a terminal.
    pub(crate) fn opens(&mut self) {
        self.hook("SessionStart", r#","source":"resume""#);
    }

    /// The harness in a terminal, or that of Hive, tells its end.
    pub(crate) fn ends(&mut self) {
        self.hook("SessionEnd", r#","reason":"prompt_input_exit""#);
    }

    /// Hive records an end of `cause`.
    pub(super) fn ends_by(&mut self, cause: EndCause) {
        let is_stop = cause == (EndCause::Stopped {});
        let end = Data::SessionEnded(hive_core::event::session::Ended {
            cause,
            harness_id: None,
        });
        let text = self.by_hive(is_stop, end);
        self.hubbed.hub.grow(vec![text]).expect("the log grows");
    }

    /// The text of an event of Hive in the session a second later, at the word of the person where `is_asked` says so.
    fn by_hive(&mut self, is_asked: bool, data: Data) -> String {
        self.clock.advance(ms(1_000));
        self.seed += 1;
        let (at, tree) = (self.clock.now(), self.part.tree);
        let person = PersonId::new(at, [90; RANDOM_BYTES]);
        let event = Event::new(EventFields {
            id: EventId::new(at, [self.seed; RANDOM_BYTES]),
            at,
            node: self.hubbed.hub.installation.node,
            source: Source::Hive,
            run: Some(tree.run),
            agent: Some(tree.agent),
            session: Some(tree.session),
            turn: None,
            actor: is_asked.then_some(Actor::Person { person }),
            data,
        });
        serde_json::to_string(&event.expect("an event")).expect("a text")
    }

    /// The process of Hive that runs from now on.
    pub(super) fn runs(&self, process: Option<Record>) {
        *self.part.runs.lock().expect("the process of the test") = process;
    }

    /// Looks, and gives what is to be recorded.
    fn looks(&mut self) -> Vec<RunsOn> {
        let held = self.part.holds().expect("what the part holds");
        let Some(look) = self.hubbed.hub.looks_at(&held) else {
            self.found = Found::default();
            return Vec::new();
        };
        let (found, due) = look.run(&self.found);
        self.found = found;
        due
    }

    fn records(&mut self, due: Vec<RunsOn>) {
        let waiting = self.hubbed.hub.records_who_runs_on(due);
        let kept = waiting.expect("the writer takes the job").kept_now();
        self.hubbed.hub.recorded(kept);
    }

    /// A whole look `after` the last one, in milliseconds.
    pub(super) fn look(&mut self, after: u64) {
        self.clock.advance(ms(after));
        let due = self.looks();
        if !due.is_empty() {
            self.records(due);
        }
    }

    /// Whether the rule of the run tree says that a process of Hive is the last one.
    pub(super) fn is_hives(&self) -> bool {
        let viewed = super::super::lock(&self.hubbed.hub.viewed);
        let last = viewed.tree.processes(self.part.tree.session);
        last.is_some_and(hive_store::projections::tree::last::Last::is_hives)
    }

    /// How often the log says that a process of Hive runs on.
    pub(super) fn taken_back(&self) -> usize {
        let resumed = of_kind(&self.hubbed, "session.resumed");
        let hives = resumed.iter().filter(|event| event["source"] == "hive");
        hives.filter(|event| event["actor"].is_null()).count()
    }

    pub(super) fn state(&mut self) -> Value {
        let session = self.part.tree.session;
        let (status, body) = get(&mut self.hubbed, &format!("/v1/sessions/{session}"));
        assert_eq!(status, 200, "{body}");
        body["item"]["state"].clone()
    }

    pub(super) fn items(&mut self) -> Vec<Value> {
        let (status, body) = get(&mut self.hubbed, "/v1/inbox");
        assert_eq!(status, 200, "{body}");
        body["items"].as_array().expect("items").clone()
    }

    /// The daemon starts again over the log as it is.
    fn restarts(&mut self) {
        use hive_store::contract::Writer as _;
        let (moved, texts) = (Arc::clone(&self.clock), self.hubbed.texts());
        let node = self.hubbed.hub.installation.node;
        self.hubbed = hub_with(11, move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = moved;
            parts.installation.node = node;
            parts.store.append(texts).expect("the store takes the log");
            parts.door.steer = true;
            let given = Given {
                token: Some(token),
                sanitizer: Some(Arc::new(Clean)),
                ..Given::default()
            };
            Hub::with(parts, given)
        });
        let launches = Arc::clone(&self.part) as Arc<dyn Launches>;
        self.hubbed.hub.launched_by(launches);
        self.found = Found::default();
    }
}

/// [`AGAIN_MS`], as the clock of the tests takes it.
pub(super) fn again() -> u64 {
    u64::try_from(AGAIN_MS).expect("a time")
}

/// The end of the terminal is taken back after the second look, ten seconds after the first one, and not before. It is
/// written once for that end, whichever daemon looks, and once more for the next one.
#[test]
fn a_terminal_that_was_closed_beside_hives_process_is_taken_back_once() {
    for mut case in [Case::new(), Case::launched()] {
        taken_back_once(&mut case);
    }
}

fn taken_back_once(case: &mut Case) {
    for round in 1..=2 {
        case.opens();
        case.ends();
        assert_eq!(case.state(), "ended", "{round}");
        case.look(0);
        case.look(again() - 1);
        assert_eq!(case.taken_back(), round - 1, "{round}: a second look only");
        if round == 2 {
            // What a look found goes with its daemon.
            case.restarts();
            case.look(0);
            case.look(again() - 1);
            assert_eq!(case.taken_back(), round - 1, "the first look of a daemon");
        }
        case.look(1);
        assert_eq!(case.taken_back(), round, "{round}");
        assert_eq!(case.state(), "idle", "{round}");
        let asked = case.part.asked.load(Ordering::SeqCst);
        for restarts in [false, true] {
            if restarts {
                case.restarts();
            }
            case.look(0);
            case.look(60_000);
            assert_eq!(case.taken_back(), round, "{round}: once for an end");
        }
        let now = case.part.asked.load(Ordering::SeqCst);
        assert_eq!(now, asked, "no end stands, so nobody is asked");
    }
    let resumed = of_kind(&case.hubbed, "session.resumed").pop();
    let resumed = resumed.expect("the record");
    let place = ["session", "agent", "run", "turn"].map(|id| resumed[id].clone());
    let tree = case.part.tree;
    let its = [
        json!(tree.session),
        json!(tree.agent),
        json!(tree.run),
        Value::Null,
    ];
    assert_eq!(place, its);
}

/// A harness that ends tells its end first and runs on for some seconds. Nothing takes that end back, however often
/// it is looked at meanwhile, and nothing does where the id of the process is another one's by the second look.
#[test]
fn a_process_that_is_ending_is_not_taken_for_one_that_runs_on() {
    let another = |change: fn(&mut Record)| {
        let mut process = PROCESS;
        change(&mut process);
        Some(process)
    };
    for (what, then) in [
        ("it is gone", None),
        ("another process", another(|process| process.harness += 1)),
        (
            "its id is another one's",
            another(|process| process.start = Some(99)),
        ),
        (
            "another boot",
            another(|process| process.boot = Some(uuid::Uuid::from_bytes([3; 16]))),
        ),
    ] {
        let mut case = Case::new();
        case.ends();
        for after in [0, 3_000, 3_000, 3_999] {
            case.look(after);
        }
        case.runs(then);
        case.look(1);
        case.look(2_000);
        assert_eq!(case.taken_back(), 0, "{what}");
        assert_eq!(case.state(), "ended", "{what}");
    }

    // The end of a terminal was looked at, and the next one may be that of Hive's own process.
    let mut case = Case::new();
    case.ends();
    case.look(0);
    case.opens();
    case.ends();
    case.look(again());
    assert_eq!(case.taken_back(), 0, "the first look at this end");
    case.look(again());
    assert_eq!(case.taken_back(), 1);

    // One that takes longer is taken for one that runs on, and its end is written by the part that holds it.
    let mut case = Case::new();
    case.ends();
    case.look(0);
    case.look(again());
    assert_eq!(case.state(), "idle");
    case.runs(None);
    case.ends_by(EndCause::Lost {});
    case.look(0);
    case.look(again());
    assert_eq!((case.state(), case.taken_back()), (json!("ended"), 1));
}

/// What came between the second look and the job of the writer counts: the person who is in the session again, another
/// end, a stop, and the process that went.
#[test]
fn the_writer_asks_once_more_before_it_takes_an_end_back() {
    type Comes = fn(&mut Case);
    let comes: [(&str, Comes, usize); 5] = [
        ("nothing", |_| {}, 1),
        ("the person is in it again", Case::opens, 0),
        (
            "another end",
            |case| {
                case.opens();
                case.ends();
            },
            0,
        ),
        ("a stop", |case| case.ends_by(EndCause::Stopped {}), 0),
        ("the process went", |case| case.runs(None), 0),
    ];
    for (what, comes, taken_back) in comes {
        let mut case = Case::new();
        case.opens();
        case.ends();
        case.look(0);
        case.clock.advance(ms(again()));
        let due = case.looks();
        assert_eq!(due.len(), 1, "{what}");
        comes(&mut case);
        case.records(due);
        assert_eq!(case.taken_back(), taken_back, "{what}");
    }
}

/// The system is asked only of a session that the part holds and of which an end stands that was no stop: a stop that
/// was not carried out is the part's to say. While the person is in the session again, nothing is looked at.
#[test]
fn a_look_asks_of_nothing_but_an_end_that_stands() {
    type Comes = fn(&mut Case);
    let comes: [(&str, Comes, u64); 6] = [
        ("an end", Case::ends, 1),
        ("it goes on", |_| {}, 0),
        (
            "the person is in it",
            |case| {
                case.opens();
                case.ends();
                case.opens();
            },
            0,
        ),
        ("a stop", |case| case.ends_by(EndCause::Stopped {}), 0),
        (
            "a stop behind an end",
            |case| {
                case.ends();
                case.ends_by(EndCause::Stopped {});
            },
            0,
        ),
        (
            "the part let it go",
            |case| {
                case.ends();
                case.part.holds.store(false, Ordering::SeqCst);
            },
            0,
        ),
    ];
    for (what, comes, asked) in comes {
        let mut case = Case::new();
        comes(&mut case);
        case.look(0);
        assert_eq!(case.part.asked.load(Ordering::SeqCst), asked, "{what}");
        assert_eq!(case.found.is_empty(), asked == 0, "{what}");
        let asks_again = case.found.is_empty() || !case.looks().is_empty();
        assert_eq!(asks_again, asked == 0, "{what}: nothing is due at once");
        assert_eq!(case.taken_back(), 0, "{what}");
    }
}

/// A clock that was set back measures nothing, so the ten seconds begin anew.
#[test]
fn a_clock_that_was_set_back_begins_anew() {
    let mut case = Case::new();
    case.ends();
    case.look(0);
    let before = case.clock.now().unix_millis() - 3_600_000;
    (case.clock).set(Timestamp::from_unix_millis(before).expect("a time"));
    case.look(0);
    case.look(again() - 1);
    assert_eq!(case.taken_back(), 0);
    case.look(1);
    assert_eq!(case.taken_back(), 1);
    assert_eq!(case.state(), "idle", "the record comes after the end");
}

/// The hub asks for a look soon where a hook told an end, and where the stream of a process of Hive asks for a
/// permission, and for nothing else.
#[test]
fn an_end_and_a_request_of_the_stream_ask_for_a_look() {
    let mut case = Case::new();
    let soon = case.hubbed.hub.looks_soon();
    let asked = || std::pin::pin!(soon.notified()).enable();
    assert!(asked(), "the person closed it before Hive went on with it");
    case.opens();
    let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
    case.hook("PreToolUse", &call.replace("toolu_01", "toolu_00"));
    case.hook(
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
    assert!(!asked(), "what a terminal does says nothing");
    case.ends();
    assert!(asked(), "an end");
    case.hook("PreToolUse", call);
    assert!(!asked(), "once");
    case.streams();
    assert!(asked(), "the process of Hive asks");
}

impl Case {
    /// The process of Hive asks on its stream for the permission of the call `toolu_01`.
    pub(super) fn streams(&mut self) {
        self.clock.advance(ms(1_000));
        let observed = streamed(&self.hubbed, &self.clock, self.part.tree, "{}");
        assert_eq!(observed.events.len(), 1, "{:?}", observed.skipped);
        taken(&mut self.hubbed, observed);
    }
}

/// What Hive's process asked is no one's to answer through Hive while the rule says that the person holds the
/// session, whether it asked before the terminal was closed or after. Once its end is taken back, the person is asked
/// and the answer is taken.
#[test]
fn what_hives_process_asked_is_answered_once_the_end_is_taken_back() {
    for before in [true, false] {
        let mut case = Case::new();
        assert!(case.is_hives(), "the premise");
        let call = r#","tool_name":"Bash","tool_use_id":"toolu_01","tool_input":{}"#;
        case.opens();
        if before {
            case.hook("PreToolUse", call);
            case.streams();
            let item = case.items().remove(0);
            assert_eq!(item["way"]["kind"], "session", "{item}");
        }
        case.ends();
        if before {
            assert_eq!(case.items(), Vec::<Value>::new(), "its end is told");
        } else {
            case.hook("PreToolUse", call);
            case.streams();
            let item = case.items().remove(0);
            assert_ne!(item["way"]["kind"], "session", "{item}");
            let (status, body) = case.answers(1, &item);
            assert_eq!(status, 422, "{body}");
        }
        case.look(0);
        case.look(again());
        assert_eq!(case.taken_back(), 1);
        let items = case.items();
        assert_eq!(items.len(), 1, "before: {before}, {items:?}");
        assert_eq!(items[0]["way"]["kind"], "session", "{items:?}");
        let (status, body) = case.answers(2, &items[0]);
        assert_eq!(status, 202, "before: {before}, {body}");
    }
}

impl Case {
    /// The person lets the call of `item` run.
    fn answers(&mut self, n: u8, item: &Value) -> (u16, Value) {
        let path = format!("/v1/inbox/{}/answer", item["item"].as_str().expect("an id"));
        send(&mut self.hubbed, n, &path, &json!({"choice": 0}))
    }
}
