//! In which folder an item was asked that a line of the stream of a launched session raises. The line names
//! none, so the item keeps the folder of the launch where the hook of the call that it asks about named that
//! one (`inbox/called.rs`), and the person is asked in every other case.

use hive_core::place::System;
use serde_json::json;

use super::*;
use crate::daemon::hub::testing::Noted;
use crate::sanitizer::HomeSanitizer;
use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

/// The folder of the launch.
const SHOP: &str = "/work/shop";

/// What the log holds of a launch: its run and its agent, the start of its session, and the launch.
const WHOLE: [&str; 3] = ["tree", "session", "launch"];

/// The session `s1` that Hive launched in [`SHOP`], and the hub that takes its hooks and its stream.
struct Streaming {
    hubbed: Hubbed,
    clock: Arc<SimulatedClock>,
    tree: Tree,
    hooks: u8,
}

impl Streaming {
    fn new() -> Self {
        Self::holding(&WHOLE)
    }

    /// The same, where the log holds `parts` of [`WHOLE`] alone.
    fn holding(parts: &[&str]) -> Self {
        let mut case = Self::over(Vec::new(), None);
        case.starts(SHOP, parts);
        case
    }

    /// A hub over a log of `texts` behind the sanitizer `guard`, which knows the launch of the session.
    fn over(texts: Vec<String>, guard: Option<HomeSanitizer>) -> Self {
        use hive_store::contract::Writer as _;
        let (tested, _) = hive_claude::versions::TESTED[0];
        let declaration = hive_claude::adapter::declaration();
        let at = Timestamp::from_unix_millis(i64::try_from(T0).expect("a time")).expect("a time");
        let clock = Arc::new(SimulatedClock::new(at));
        let moved = Arc::clone(&clock);
        let mut hubbed = hub_with(7, move |mut parts, token| {
            parts.adapters = vec![Arc::new(ClaudeCode::observing())];
            parts.clock = moved;
            parts.door.steer = true;
            parts.store.append(texts).expect("the store takes the log");
            Hub::with(
                parts,
                Given {
                    token: Some(token),
                    guard,
                    ..Given::default()
                },
            )
        });
        let id = ExternalId::from_reported("s1").expect("an id");
        let node = hubbed.hub.installation.node;
        let by_hand = Tree::by_hand(&declaration.harness, declaration.session_ids, node, &id);
        let tree = Tree::new(
            RunId::new(at, [5; RANDOM_BYTES]),
            AgentId::new(at, [6; RANDOM_BYTES]),
            by_hand.session,
        );
        (hubbed.hub).launched_by(Launched::within("s1", tested, tree));
        Self {
            hubbed,
            clock,
            tree,
            hooks: 20,
        }
    }

    /// The session starts in `folder`, and the log holds `parts` of [`WHOLE`].
    fn starts(&mut self, folder: &str, parts: &[&str]) {
        if parts.contains(&"session") {
            self.hook(folder, "SessionStart", json!({"source": "startup"}));
        }
        let mut texts = Vec::new();
        if parts.contains(&"tree") {
            texts.extend(starts_of(self.tree, &mut self.hubbed));
        }
        if parts.contains(&"launch") {
            let place = json!({
                "node": self.hubbed.hub.installation.node,
                "run": self.tree.run,
                "agent": self.tree.agent,
                "session": self.tree.session,
            });
            texts.push(launch_of(&place, self.clock.now()));
        }
        self.hubbed.hub.grow(texts).expect("the log grows");
    }

    /// The log takes a placement that Hive chose for the session, in `folder`, where it had worked before.
    fn is_placed_in(&mut self, folder: &str) {
        self.calls("toolu_00", folder, json!({}));
        let recorded = of_kind(&self.hubbed, "workspace.recorded").into_iter();
        let mut there = recorded.filter(|event| event["data"]["folder"] == folder);
        let workspace =
            there.next().expect("the log knows the folder")["data"]["workspace"].clone();
        let node = self.hubbed.hub.installation.node;
        let decided = json!({
            "id": EventId::new(self.clock.now(), [14; RANDOM_BYTES]),
            "at": self.clock.now(),
            "node": node,
            "source": "hive",
            "run": self.tree.run,
            "agent": self.tree.agent,
            "session": self.tree.session,
            "turn": null,
            "actor": null,
            "version": 1,
            "kind": "placement.decided",
            "data": {
                "level": "enforce",
                "placement": {
                    "harness": "claude-code", "node": node, "workspace": workspace, "tier": "fast",
                    "model": "haiku-5.5", "effort": null, "account": null,
                    "reason": {
                        "harness": null, "tier": {"kind": "rule", "rule": "texts", "project": null},
                        "downgraded_from": null, "account": null, "node": null, "workspace": null,
                    },
                },
            },
        });
        (self.hubbed.hub.grow(vec![decided.to_string()])).expect("the log grows");
    }

    /// Posts the hook `point` of the session, which names `folder`, with `more` in its input.
    fn hook(&mut self, folder: &str, point: &str, more: Value) {
        self.hooks += 1;
        self.clock.advance(ms(10));
        let mut input = json!({
            "hook_event_name": point,
            "session_id": "s1",
            "prompt_id": "p1",
            "cwd": folder,
        });
        for (key, value) in more.as_object().expect("an object") {
            input[key] = value.clone();
        }
        let now = self.clock.now().unix_millis();
        let stamp = format!("{now}.{}", format!("{:02x}", self.hooks).repeat(16));
        let token = self.hubbed.token.clone();
        let path = "/hooks/claude-code";
        let input = input.to_string();
        let answer = (self.hubbed).ask("POST", path, &token, &[(STAMP, &stamp)], input.as_bytes());
        assert_eq!(answer.status, 200, "{input}");
    }

    /// The hook of the call `call` of `Bash`, which names `folder`, with `more` in its input.
    fn calls(&mut self, call: &str, folder: &str, more: Value) {
        let mut input = json!({"tool_name": "Bash", "tool_use_id": call, "tool_input": {}});
        for (key, value) in more.as_object().expect("an object") {
            input[key] = value.clone();
        }
        self.hook(folder, "PreToolUse", input);
    }

    /// What the control makes of the line that asks for the permission of the call `toolu_01`.
    fn line(&self) -> Observed {
        let line = streamed(&self.hubbed, &self.clock, self.tree, "{}");
        assert_eq!(line.events.len(), 1, "the call is open: {:?}", line.skipped);
        line
    }

    /// Takes the line `observed`, and gives the item that it raises and the folder that the daemon keeps
    /// with it.
    fn asks(&mut self, observed: Observed) -> (Value, Option<String>) {
        taken(&mut self.hubbed, observed);
        let mut raised = of_kind(&self.hubbed, "needs_you.raised");
        assert_eq!(raised.len(), 1, "{raised:?}");
        let raised = raised.remove(0);
        let item = serde_json::from_value(raised["data"]["id"].clone()).expect("the id of an item");
        let folder = self.hubbed.hub.standing.saw_asked_in(item);
        let folder = folder.map(|folder| folder.to_str().expect("a text").to_owned());
        (raised, folder)
    }

    /// The folder that the daemon keeps with the item of the request for the call `toolu_01`.
    fn asked_in(&mut self) -> Option<String> {
        let line = self.line();
        self.asks(line).1
    }
}

/// The rules of a folder answer an item of the stream as they answer one of a hook: by the folder in which the
/// session asked.
#[test]
fn an_item_of_the_stream_keeps_the_folder_of_the_launch() {
    let mut case = Streaming::new();
    case.calls("toolu_01", SHOP, json!({}));
    assert_eq!(
        case.asked_in().as_deref(),
        Some(SHOP),
        "look at folder_of_the_launch in crates/hive/src/daemon/hub.rs"
    );
    // The hook of the call counts, and not where the session was before it or is after it.
    let mut case = Streaming::new();
    case.calls("toolu_00", "/work/other", json!({}));
    case.calls("toolu_01", SHOP, json!({}));
    case.calls("toolu_02", "/work/other", json!({}));
    assert_eq!(case.asked_in().as_deref(), Some(SHOP));
}

/// The person is asked where it is not certain that the session asks in the folder of its launch.
#[test]
fn an_item_of_the_stream_has_no_folder_where_the_one_of_the_launch_is_not_certain() {
    type Calls<'a> = &'a [(&'a str, &'a str)];
    let cases: [(&str, &[&str], Calls<'_>); 7] = [
        ("it changed its folder", &WHOLE, &[("/work/other", "")]),
        ("a worker elsewhere", &WHOLE, &[("/work/other", "w1")]),
        (
            "two hooks of one call",
            &WHOLE,
            &[(SHOP, ""), ("/work/other", "")],
        ),
        (
            "the other way round",
            &WHOLE,
            &[("/work/other", ""), (SHOP, "")],
        ),
        ("two that made it", &WHOLE, &[(SHOP, ""), (SHOP, "w1")]),
        ("no launch", &["tree", "session"], &[(SHOP, "")]),
        ("no start", &["tree", "launch"], &[(SHOP, "")]),
    ];
    for (name, parts, calls) in cases {
        let mut case = Streaming::holding(parts);
        for (folder, worker) in calls {
            let more = match *worker {
                "" => json!({}),
                worker => a_worker(worker),
            };
            case.calls("toolu_01", folder, more);
        }
        let line = case.line();
        let (raised, folder) = case.asks(line);
        let of_a_worker = raised["agent"] != json!(case.tree.agent);
        assert_eq!(of_a_worker, calls[0].1 == "w1", "{name}: {raised}");
        assert_eq!(
            folder, None,
            "{name}: folder_of_the_launch in crates/hive/src/daemon/hub.rs"
        );
    }
}

/// A placement that Hive chose for the session, and that names another folder, moves no start: the folder of the
/// launch is the one in which the session started.
#[test]
fn an_item_of_the_stream_keeps_the_folder_of_the_start_whatever_placement_was_chosen_since() {
    let kept = [SHOP, "/work/other"].map(|folder| {
        let mut case = Streaming::new();
        case.is_placed_in("/work/other");
        case.calls("toolu_01", folder, json!({}));
        case.asked_in()
    });
    assert_eq!(
        kept,
        [Some(SHOP.to_owned()), None],
        "look at folder_of_the_launch in crates/hive/src/daemon/hub.rs"
    );
}

/// What the hooks of the worker `worker` name beside those of the session's own agent.
fn a_worker(worker: &str) -> Value {
    json!({"agent_id": worker, "agent_type": "Explore"})
}

/// A worker starts in `folder` and makes a call there, as each of its hooks names it. Gives whether the item of
/// that call is the worker's, and the folder that the daemon keeps with it.
fn a_worker_asks_in(folder: &str) -> (bool, Option<String>) {
    let mut case = Streaming::new();
    case.hook(folder, "SubagentStart", a_worker("w1"));
    case.calls("toolu_01", folder, a_worker("w1"));
    let line = case.line();
    let (raised, kept) = case.asks(line);
    let id = ExternalId::from_reported("w1").expect("an id");
    let worker = AgentId::worker(case.tree.session, &id);
    (raised["agent"] == json!(worker), kept)
}

/// A worker that has no worktree of its own works in the folder of the session, and each of its hooks names that one.
#[test]
fn a_call_of_a_worker_in_the_folder_of_the_launch_keeps_it() {
    let asked = a_worker_asks_in(SHOP);
    assert_eq!(
        asked,
        (true, Some(SHOP.to_owned())),
        "look at folder_of_the_launch in crates/hive/src/daemon/hub.rs"
    );
}

/// The harness makes the worktree of a worker below the folder of the session, and each hook of the worker names it.
/// The rules of that folder answer below it as well, and this item stays the person's.
#[test]
fn a_call_of_a_worker_in_a_worktree_of_its_own_has_no_folder() {
    let asked = a_worker_asks_in("/work/shop/.claude/worktrees/agent-w1");
    assert_eq!(
        asked,
        (true, None),
        "look at folder_of_the_launch in crates/hive/src/daemon/hub.rs"
    );
}

/// The line and the hook of a call do not say the same of who made it. That is the case of a call that Hive did
/// not hold as its line came: the agent of such an item is the one that the line names. The item of a call that
/// Hive held has the agent of its hook, whatever the line names, so there the two are not told apart.
#[test]
fn an_item_of_the_stream_has_no_folder_where_its_hook_names_another_agent() {
    let by = |more: &Value| {
        let mut case = Streaming::new();
        case.calls("toolu_01", SHOP, more.clone());
        case
    };
    let (own, one, other) = (json!({}), a_worker("w1"), a_worker("w2"));
    for (hook, line) in [(&own, &one), (&one, &own), (&one, &other)] {
        let (mut case, asks) = (by(hook), by(line).line());
        assert_ne!(case.line().events[0].agent, asks.events[0].agent);
        assert_eq!(case.asks(asks).1, None, "the hook {hook}, the line {line}");
    }
}

/// The folder of a call stands in memory alone, so it is not known where its hook did not come, or came before
/// the daemon started.
#[test]
fn an_item_of_the_stream_has_no_folder_where_this_daemon_took_no_hook_of_its_call() {
    let mut came = Streaming::new();
    came.calls("toolu_01", SHOP, json!({}));
    let mut lost = Streaming::new();
    lost.calls("toolu_00", SHOP, json!({}));
    assert_eq!(lost.asks(came.line()).1, None, "the hook did not come");
    let mut after = Streaming::over(came.hubbed.texts(), None);
    after.clock.advance(ms(1_000));
    after.hooks = 40;
    after.calls("toolu_02", SHOP, json!({}));
    assert_eq!(after.asked_in(), None, "the daemon started since");
    assert_eq!(came.asked_in().as_deref(), Some(SHOP), "the premise");
}

/// The disk is asked about the folder later, so it is kept as it came, while the log holds it masked.
#[test]
fn an_item_of_the_stream_keeps_the_folder_as_it_came() {
    let (sanitizer, _, _) = guarding();
    sanitizer.ready();
    let folder = format!("/srv/{VALUE}/shop");
    let mut case = Streaming::over(Vec::new(), Some(sanitizer));
    case.starts(&folder, &WHOLE);
    case.calls("toolu_01", &folder, json!({}));
    assert_eq!(case.asked_in(), Some(folder));
    let texts = case.hubbed.texts();
    assert!(texts.iter().all(|text| !text.contains(VALUE)), "{texts:?}");
    assert!(texts.iter().any(|text| text.contains(HANDLE)), "{texts:?}");
}

/// Two spellings of one folder are one place.
#[test]
fn an_item_of_the_stream_keeps_the_folder_of_the_launch_in_another_spelling() {
    let mut case = Streaming::over(Vec::new(), None);
    let places = Arc::new(Noted::new(System::Windows, &[]));
    case.hubbed.hub.resolve_on(places);
    case.starts(r"C:\work\shop", &WHOLE);
    case.calls("toolu_01", "c:/work/shop", json!({}));
    assert_eq!(case.asked_in().as_deref(), Some("c:/work/shop"));
}
