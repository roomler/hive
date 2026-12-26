use std::sync::atomic::AtomicU8;
use std::sync::{Arc, Mutex};

use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;
use hive_store::contract::MemoryStore;
use serde_json::Value;

use super::*;
use crate::daemon::hub::testing::{Cutting, DROPPED, Hubbed, NOT_COMMITTED, hub_with};
use crate::daemon::hub::{Given, Hub};
use crate::daemon::stamp::{SEED_BYTES, STAMP};

/// The time on the clock of the hub of a test.
const AT_MS: i64 = 1_893_484_800_000;

/// The path of the hooks of Claude Code.
const HOOK: &str = "/hooks/claude-code";

/// The stamp `n`, `after` milliseconds after the first.
fn stamp(n: u8, after: u64) -> Stamp {
    let after = i64::try_from(after).expect("a short time");
    Stamp {
        at: Timestamp::from_unix_millis(AT_MS + after).expect("a time"),
        seed: [n; SEED_BYTES],
    }
}

/// What the input of a call or an agent `id` at `point` names.
fn name(point: &str, session: &str, id: &str) -> Option<Name> {
    let input = format!(
        r#"{{"session_id":"{session}","hook_event_name":"{point}","tool_name":"Bash","tool_use_id":"{id}","agent_id":"a-{id}"}}"#
    );
    Name::of("claude-code", input.as_bytes())
}

/// A call at `PostToolUse`.
fn call(id: &str) -> Name {
    name("PostToolUse", "one", id).expect("a call names its id")
}

/// A start of an agent.
fn start(id: &str) -> Name {
    name("SubagentStart", "one", id).expect("a start names its agent")
}

/// Whichever of the two inputs of one firing comes first is taken, and the other finds it.
#[test]
fn the_second_of_two_hooks_of_one_firing_finds_the_first() {
    for (first, second) in [(Door::Key, Door::Token), (Door::Token, Door::Key)] {
        for named in [call("t1"), start("t1")] {
            let mut twins = Twins::default();
            assert!(
                !twins.found(&named, first, &stamp(1, 0)).is_some(),
                "nothing is taken yet"
            );
            twins.take(named.clone(), first, stamp(1, 0));
            assert!(
                twins.found(&named, second, &stamp(2, 40)).is_some(),
                "{named:?}"
            );
            assert!(
                !twins.found(&named, second, &stamp(3, 60)).is_some(),
                "one input is the twin of one other: {named:?}"
            );
        }
    }
}

/// An agent that is taken up again starts again under its id, so each of its starts is taken
/// once, by either door, and two starts that came through one door are two.
#[test]
fn an_agent_that_starts_again_is_taken_again() {
    let mut twins = Twins::default();
    let agent = start("a");
    twins.take(agent.clone(), Door::Key, stamp(1, 0));
    assert!(twins.found(&agent, Door::Token, &stamp(2, 10)).is_some());
    assert!(
        !twins.found(&agent, Door::Key, &stamp(3, 1_000)).is_some(),
        "the second start"
    );
    twins.take(agent.clone(), Door::Key, stamp(3, 1_000));
    assert!(twins.found(&agent, Door::Token, &stamp(4, 1_010)).is_some());

    twins.take(agent.clone(), Door::Token, stamp(5, 2_000));
    assert!(
        !twins.found(&agent, Door::Token, &stamp(6, 2_500)).is_some(),
        "one door, two starts"
    );
}

/// A call has its id to itself, so two inputs of it are twins also where both came with the token,
/// as where the hook of setup did not know that the hook of the launch runs beside it.
#[test]
fn two_inputs_of_one_call_are_twins_through_one_door() {
    let mut twins = Twins::default();
    twins.take(call("t1"), Door::Token, stamp(1, 0));
    assert!(
        twins
            .found(&call("t1"), Door::Token, &stamp(2, 10))
            .is_some()
    );
}

/// An input of another call, session or point is no twin, nor is one that lies too far away in
/// time, on either side, nor the same input come again.
#[test]
fn an_input_of_something_else_is_no_twin() {
    let mut twins = Twins::default();
    let taken = stamp(1, 2 * WITHIN_MS);
    twins.take(call("t1"), Door::Key, taken);
    let near = stamp(2, 2 * WITHIN_MS + 10);
    for (case, other, at) in [
        ("another call", call("t2"), near),
        (
            "another session",
            name("PostToolUse", "two", "t1").expect("a call"),
            near,
        ),
        (
            "another point",
            name("PreToolUse", "one", "t1").expect("a call"),
            near,
        ),
        ("later", call("t1"), stamp(2, 3 * WITHIN_MS + 1)),
        ("earlier", call("t1"), stamp(2, WITHIN_MS - 1)),
        ("the same input", call("t1"), taken),
    ] {
        assert!(!twins.found(&other, Door::Token, &at).is_some(), "{case}");
    }
    assert!(
        twins
            .found(&call("t1"), Door::Token, &stamp(2, WITHIN_MS))
            .is_some()
    );
}

/// The hook of a launch has longer at a call than the one of setup, and may begin as late as that.
#[test]
fn the_hook_of_a_launch_that_began_late_is_still_a_twin() {
    let mut twins = Twins::default();
    twins.take(call("t1"), Door::Key, stamp(1, 0));
    let late = u64::from(hive_claude::launch::rules::STOPS_AFTER) * 1_000;
    let found = twins.found(&call("t1"), Door::Token, &stamp(2, late));
    assert!(found.is_some());
}

/// An input whose group was not kept is the twin of none, and the record is bounded.
#[test]
fn an_input_that_was_not_kept_is_forgotten_and_the_oldest_goes_first() {
    let mut twins = Twins::default();
    twins.take(call("t1"), Door::Key, stamp(1, 0));
    twins.not_kept(&stamp(1, 0));
    assert!(
        !twins
            .found(&call("t1"), Door::Token, &stamp(2, 10))
            .is_some()
    );

    for n in 0..=MOST {
        twins.take(call(&format!("n{n}")), Door::Key, stamp(1, 0));
    }
    assert_eq!(twins.0.len(), MOST);
    assert!(
        !twins
            .found(&call("n0"), Door::Token, &stamp(2, 10))
            .is_some(),
        "the oldest went"
    );
    assert!(
        twins
            .found(&call("n1"), Door::Token, &stamp(2, 10))
            .is_some()
    );
}

/// An input that has no id of its own, or does not read, names nothing.
#[test]
fn an_input_without_an_id_of_its_own_names_nothing() {
    for point in [
        "PermissionRequest",
        "UserPromptSubmit",
        "SubagentStop",
        "Stop",
    ] {
        assert_eq!(name(point, "one", "t1"), None, "{point}");
    }
    assert_eq!(name("PostToolUse", "one", ""), None, "an empty id");
    for input in [
        r#"{"session_id":"one","hook_event_name":"PostToolUse"}"#,
        r#"{"tool_use_id":"t","hook_event_name":"PostToolUse"}"#,
        r#"{"session_id":"one","hook_event_name":"PostToolUse","tool_use_id":7}"#,
        r#"{"session_id":"one","hook_event_name":"PostToolUse","tool_use_id":"t""#,
    ] {
        assert_eq!(Name::of("claude-code", input.as_bytes()), None, "{input}");
    }
    let input = br#"{"session_id":"one","hook_event_name":"PostToolUse","tool_use_id":"t"}"#;
    assert_eq!(Name::of("another", input), None, "another harness");
}

/// A hub of a test with a session `one` that has begun, and the bearer of its key of the hooks.
struct Node {
    hubbed: Hubbed,
    key: String,
}

impl Node {
    fn new() -> Self {
        let mut hubbed = hub_with(7, |parts, token| {
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    ..Given::default()
                },
            )
        });
        let token = hubbed.token.clone();
        let given = hubbed.ask("POST", "/daemon/hook-key", &token, &[], b"{}");
        let given: Value = serde_json::from_slice(&given.body).expect("the key as JSON");
        let key = format!("Bearer {}", given["key"].as_str().expect("a key"));
        let mut node = Self { hubbed, key };
        node.by_token(&input("SessionStart", r#""source":"startup""#), 1);
        assert_eq!(node.kinds("session.started"), 1, "the session has begun");
        node
    }

    /// The harness posts `body` itself, with the key.
    fn by_key(&mut self, body: &[u8]) -> u16 {
        let key = self.key.clone();
        self.hubbed.ask("POST", HOOK, &key, &[], body).status
    }

    /// A shim posts `body` with the token, under the stamp `n`.
    fn by_token(&mut self, body: &[u8], n: u8) -> u16 {
        let token = self.hubbed.token.clone();
        let stamp = stamp(n, u64::from(n)).text();
        let headers = [(STAMP, stamp.as_str())];
        self.hubbed.ask("POST", HOOK, &token, &headers, body).status
    }

    /// The input `body` comes through `door`, a stamp of the token being `n`.
    fn by(&mut self, door: Door, body: &[u8], n: u8) {
        let status = match door {
            Door::Key => self.by_key(body),
            Door::Token => self.by_token(body, n),
        };
        assert_eq!(status, 200, "{door:?}");
    }

    /// The log, as JSON.
    fn log(&self) -> Vec<Value> {
        let read = |text: &String| serde_json::from_str(text).expect("an event reads");
        self.hubbed.texts().iter().map(read).collect()
    }

    /// How many events of `kind` the log holds.
    fn kinds(&self, kind: &str) -> usize {
        self.log()
            .iter()
            .filter(|event| event["kind"] == kind)
            .count()
    }

    /// Writes that Hive launched the session.
    fn launch(&mut self) {
        let log = self.log();
        let started = log
            .iter()
            .find(|event| event["kind"] == "session.started")
            .expect("the start of the session");
        fn id<T: core::str::FromStr>(event: &Value, field: &str) -> T {
            let text = event[field].as_str().expect("an id");
            text.parse().unwrap_or_else(|_| panic!("an id: {text}"))
        }
        let at = stamp(0, 0).at;
        let launched = Event::new(EventFields {
            id: hive_core::clock::Draw::given(at, [5; RANDOM_BYTES]).id(EventId::new),
            at,
            node: id(started, "node"),
            source: Source::Hive,
            run: Some(id(started, "run")),
            agent: Some(id(started, "agent")),
            session: Some(id(started, "session")),
            turn: None,
            actor: None,
            data: Data::SessionLaunched(Launched {
                rotation: None,
                carry: None,
                continues: None,
            }),
        })
        .expect("a launch");
        let text = serde_json::to_string(&launched).expect("an event is JSON");
        self.hubbed.hub.grow(vec![text]).expect("the log takes it");
    }

    /// The next job of the hub is cut as `cut` says.
    fn cuts(&mut self, cut: u8) {
        self.hubbed
            .hub
            .hand_over(move |store: MemoryStore| {
                let keeper = Cutting {
                    store: Arc::new(Mutex::new(store)),
                    cut: Arc::new(AtomicU8::new(cut)),
                };
                Ok((keeper, ()))
            })
            .expect("the keeper of the test takes the store");
    }
}

/// An input of the session `one` at `point`, with the members `more`.
fn input(point: &str, more: &str) -> Vec<u8> {
    format!(
        r#"{{"session_id":"one","prompt_id":"p1","cwd":"/work/shop","hook_event_name":"{point}",{more}}}"#
    )
    .into_bytes()
}

/// The end of a call that made a task in the harness's own list, whose event the adapter makes with an
/// id of its own.
fn task_made(call: &str) -> Vec<u8> {
    let more = format!(
        r#""tool_name":"TaskCreate","tool_use_id":"{call}","tool_input":{{}},"tool_response":{{"task":{{"id":"{call}"}}}},"duration_ms":5"#
    );
    input("PostToolUse", &more)
}

/// The start of an agent.
fn agent_started() -> Vec<u8> {
    let more = r#""agent_id":"a0000000000000001","agent_type":"Explore""#;
    input("SubagentStart", more)
}

/// The harness posts an input itself and a shim of the launch posts the same: it is kept once,
/// whichever comes first, and is still once where the shim kept it in the spool as well.
#[test]
fn an_input_of_two_hooks_is_kept_once_whichever_comes_first() {
    for (first, second) in [(Door::Key, Door::Token), (Door::Token, Door::Key)] {
        for body in [task_made("t1"), agent_started()] {
            let mut node = Node::new();
            node.by(first, &body, 2);
            let once = node.log();
            node.by(second, &body, 2);
            assert_eq!(node.log(), once, "{second:?} after {first:?}");
            node.by(Door::Token, &body, 2);
            assert_eq!(node.log(), once, "the input of the spool after {first:?}");
        }
        let mut node = Node::new();
        node.by(first, &task_made("t1"), 2);
        node.by(second, &task_made("t1"), 2);
        node.by(second, &task_made("t2"), 3);
        assert_eq!(
            node.kinds("task.created"),
            2,
            "another call is another input"
        );
    }
}

/// The hook of setup and that of the launch may both be commands, and that of setup may not know of
/// the other: the end of one call is kept once all the same.
#[test]
fn an_input_of_two_shims_is_kept_once() {
    let mut node = Node::new();
    node.by(Door::Token, &task_made("t1"), 2);
    node.by(Door::Token, &task_made("t1"), 3);
    assert_eq!(node.kinds("task.created"), 1);
}

/// An agent that starts, stops and starts again under its id is kept as often as it started, with two
/// hooks as with one.
#[test]
fn each_start_of_an_agent_is_kept_once() {
    let stopped = input(
        "SubagentStop",
        r#""agent_id":"a0000000000000001","agent_type":"Explore","stop_hook_active":false"#,
    );
    let kinds = |node: &Node| -> Vec<String> {
        let log = node.log();
        log.iter().map(|event| event["kind"].to_string()).collect()
    };
    let mut alone = Node::new();
    let mut beside = Node::new();
    for n in [2, 4] {
        alone.by(Door::Key, &agent_started(), 0);
        beside.by(Door::Key, &agent_started(), 0);
        beside.by(Door::Token, &agent_started(), n);
        alone.by(Door::Token, &stopped, n + 1);
        beside.by(Door::Token, &stopped, n + 1);
    }
    assert_eq!(kinds(&beside), kinds(&alone));
}

/// That Hive launched a session is no reason to leave an input of it aside. The person takes the
/// session up again by hand, with no hook of the launch, and the harness posts each input alone.
#[test]
fn an_input_alone_is_kept_also_in_a_session_that_hive_launched() {
    let mut node = Node::new();
    node.launch();
    assert_eq!(node.kinds("session.launched"), 1);
    let before = node.log().len();
    node.by(Door::Key, &agent_started(), 0);
    assert!(node.log().len() > before, "the start of the agent is kept");
    node.by(Door::Key, &task_made("t1"), 0);
    node.by(Door::Key, &task_made("t2"), 0);
    assert_eq!(node.kinds("task.created"), 2);
}

/// A user may have two homes side by side, each with a hook of setup in the settings of one profile.
/// The daemon of the one launched the session, and its hooks hand each input to that daemon alone,
/// while the harness posts the same input to the daemon of the other with the key of that one. Each
/// daemon keeps it once, whichever comes first.
#[test]
fn the_daemons_of_two_homes_each_keep_the_input_once() {
    for launching_first in [true, false] {
        let mut launching = Node::new();
        launching.launch();
        let mut other = Node::new();
        for (n, body) in [(2, task_made("t1")), (3, agent_started())] {
            let before = [launching.log().len(), other.log().len()];
            for launching_now in [launching_first, !launching_first] {
                if launching_now {
                    launching.by(Door::Token, &body, n);
                } else {
                    other.by(Door::Key, &body, 0);
                }
            }
            let after = [launching.log().len(), other.log().len()];
            assert!(
                after[0] > before[0] && after[1] > before[1],
                "both keep it: {before:?}, {after:?}"
            );
        }
        let made = [&launching, &other].map(|node| node.kinds("task.created"));
        assert_eq!(
            made,
            [1, 1],
            "the launching daemon first: {launching_first}"
        );
    }
}

/// Where the group of the first of two inputs did not commit, or its answer was lost, the second is
/// the only one, and is kept.
#[test]
fn an_input_whose_twin_was_not_kept_is_kept() {
    for (cut, how) in [(NOT_COMMITTED, "not committed"), (DROPPED, "dropped")] {
        let mut node = Node::new();
        node.cuts(cut);
        assert_ne!(node.by_key(&task_made("t1")), 200, "{how}");
        assert_eq!(node.kinds("task.created"), 0, "{how}: nothing is kept");
        node.by(Door::Token, &task_made("t1"), 2);
        assert_eq!(node.kinds("task.created"), 1, "{how}");
    }
}
