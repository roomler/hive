//! What the hooks of a session say of what runs in it. Every row is a list of the inputs of hooks, each with the
//! second at which it came, and goes through the adapter of Claude Code and the hub of the daemon to the log that
//! [`hive_orch::rotation::read`] reads. So no row says of a call or of the end of a turn what no hook writes. A row
//! that is written into the log by hand stands in that module.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use hive_adapter::HarnessVersion;
use hive_claude::launch::rest::{Rest, SAYS};
use hive_core::clock::{Draw, SeededEntropy, SimulatedClock};
use hive_core::event::turn::GoesOn;
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::time::Timestamp;
use hive_orch::inbox::record::Inbox;
use hive_orch::rotation::policy::Beside;
use hive_orch::rotation::read::{Held, Inside, Life, Word, inside};
use hive_orch::timers::book::Book;
use hive_store::contract::{
    Entry, MemoryStore, Reader as _, Scope, Store as _, StoreId, Writer as _,
};
use hive_store::log::follow::Followers;
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::Activity;
use hive_testkit::runner::bench;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::word::word;
use crate::daemon::hub::Hub;
use crate::daemon::hub::testing::{Hubbed, hub_with};
use crate::daemon::stamp::{STAMP, Stamp};
use crate::scheduler::{NotJoined, Scheduler, answer, follow};

/// A tool that a server gives the session.
const SERVED: &str = "mcp__ledger__add";

/// This many seconds after the session began.
fn at(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_893_484_800_000 + second * 1_000).expect("a time")
}

/// The input of the hook `name` in the first turn of the session, with these keys.
fn hook(name: &str, keys: Value) -> Value {
    let mut input = json!({
        "hook_event_name": name, "session_id": "s", "prompt_id": "p1", "cwd": "/work/shop",
    });
    for (key, value) in keys.as_object().expect("the keys of an input") {
        input[key] = value.clone();
    }
    input
}

/// The end of a turn, with what the harness says goes on after it.
fn stops_with(background: Value, prompts: Value) -> Value {
    let keys = json!({"background_tasks": background, "session_crons": prompts});
    hook("Stop", keys)
}

/// The end of a turn after which the harness says that nothing goes on.
fn stops() -> Value {
    stops_with(json!([]), json!([]))
}

/// The hook `name` of the call `id` of `tool`.
fn of_call(name: &str, tool: &str, id: &str) -> Value {
    let keys = json!({
        "tool_name": tool, "tool_use_id": id, "tool_input": {}, "tool_response": {}, "duration_ms": 5,
    });
    hook(name, keys)
}

fn calls(tool: &str, id: &str) -> Value {
    of_call("PreToolUse", tool, id)
}

fn ran(tool: &str, id: &str) -> Value {
    of_call("PostToolUse", tool, id)
}

/// The end of a call of the server's tool, which ran for this many milliseconds, or for `null` where the harness
/// does not say it.
fn served_for(duration: impl Into<Value>) -> Value {
    let mut end = ran(SERVED, "t1");
    end["duration_ms"] = duration.into();
    end
}

/// What holds a session that called this tool, which may have left something.
fn left(name: &str) -> Option<Held> {
    Some(Held::Left(
        ExternalId::try_from(name.to_owned()).expect("a name"),
    ))
}

/// What holds a session of which the harness counted this in an input like that of `Stop`.
fn counted(background: Value, timed_prompts: u64) -> Option<Held> {
    let goes_on = json!({"background": background, "timed_prompts": timed_prompts});
    let goes_on: GoesOn = serde_json::from_value(goes_on).expect("a count");
    Some(Held::Counted(goes_on))
}

/// This input as a worker of the session gives it.
fn by_a_worker(mut input: Value) -> Value {
    input["agent_id"] = json!("a11");
    input["agent_type"] = json!("Explore");
    input
}

/// This input in another turn of the session.
fn in_turn(prompt: &str, mut input: Value) -> Value {
    input["prompt_id"] = json!(prompt);
    input
}

/// Gives the hub these inputs in this order, each with its second.
fn give(hub: &mut Hubbed, hooks: &[(i64, Value)]) {
    let bearer = hub.token.clone();
    for (nth, (second, input)) in (1_u8..).zip(hooks) {
        let stamp = Stamp {
            at: at(*second),
            seed: [nth; 16],
        };
        let headers = [(STAMP, stamp.text())];
        let headers = headers
            .each_ref()
            .map(|(name, text)| (*name, text.as_str()));
        let body = input.to_string();
        let target = "/hooks/claude-code";
        let answer = hub.ask("POST", target, &bearer, &headers, body.as_bytes());
        assert_eq!(answer.status, 200, "{body}");
    }
}

/// A hub that was given the start of the session, its first prompt a second later, and these inputs.
fn told(hooks: &[(i64, Value)]) -> Hubbed {
    let mut hub = hub_with(7, |parts, _| Hub::new(parts));
    give(&mut hub, &begins());
    give(&mut hub, hooks);
    hub
}

fn begins() -> [(i64, Value); 2] {
    let start = hook("SessionStart", json!({"source": "startup"}));
    let prompt = hook("UserPromptSubmit", json!({"prompt": "Count the files."}));
    [(0, start), (1, prompt)]
}

/// The stop of the turn by the person.
fn interrupts() -> Value {
    hook("Interrupt", json!({"source": "user", "reason": "stop"}))
}

/// What the log of the hub says of its one session.
fn read(hub: &Hubbed) -> (Inside, Life) {
    let texts = hub.texts();
    let session = texts.iter().find_map(|text| {
        let event: Value = serde_json::from_str(text).expect("an event is JSON");
        serde_json::from_value::<SessionId>(event["session"].clone()).ok()
    });
    let session = session.expect("a session");
    let id = StoreId::new(Draw::given(at(0), [5; RANDOM_BYTES]));
    let mut store = MemoryStore::new(id);
    store.append(texts).expect("the store in memory appends");
    read_store(&store, session)
}

/// What this store holds of the session.
fn read_store(store: &MemoryStore, session: SessionId) -> (Inside, Life) {
    let mut seen = Followers::new();
    seen.add(Tree::default()).expect("one tree");
    seen.add(Activity::default()).expect("one activity");
    seen.add(Inbox::new()).expect("one inbox");
    seen.rebuild(&store.reader()).expect("the store reads");
    let inside = inside(
        session,
        seen.get::<Tree>().expect("a tree"),
        seen.get::<Activity>().expect("activity"),
        seen.get::<Inbox>().expect("an inbox"),
    );
    let most = NonZeroUsize::new(1_000).expect("not zero");
    let page = store.reader().read(&Scope::Session(session), None, most);
    let page = page.expect("the store reads");
    assert!(!page.more);
    let mut life = Life::default();
    for entry in &page.entries {
        if let Entry::Event(event) = entry {
            life.take(event);
        }
    }
    (inside.expect("the tree holds the session"), life)
}

/// What holds the session of these inputs, while its harness says that it rests.
fn held(hooks: &[(i64, Value)]) -> Option<Held> {
    let (inside, life) = read(&told(hooks));
    inside.held(&life, &Word::Rests)
}

/// Every row that does not hold, so that one run says all of them.
#[derive(Default)]
struct Rows(Vec<String>);

impl Rows {
    fn row(&mut self, name: &str, held: Option<&Held>, expected: Option<&Held>) {
        if held != expected {
            let word = |held: Option<&Held>| held.map_or("is free".to_owned(), Held::to_string);
            let (is, should) = (word(held), word(expected));
            self.0
                .push(format!("{name}: it {is} ({held:?}), and not: {should}"));
        }
    }
}

impl Drop for Rows {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            assert!(self.0.is_empty(), "{:#?}", self.0);
        }
    }
}

/// A session is free once the hook of the end of its turn counted nothing and its harness says that it rests.
#[test]
fn a_session_is_free_once_the_hook_of_its_end_counted_nothing() {
    let mut rows = Rows::default();
    let of =
        |kind: &str| json!([{"id": "b1", "type": kind, "status": "running", "command": "make"}]);
    let other = json!([{"kind": "other", "count": 1}]);
    for (name, end, expected) in [
        ("nothing", stops(), None),
        // The harness says by itself when a command is over, so the count of a turn that is over says no more.
        ("a command", stops_with(of("shell"), json!([])), None),
        (
            "work of a kind that nobody knows",
            stops_with(of("something new"), json!([])),
            counted(other, 0),
        ),
        (
            "an alarm",
            stops_with(json!([]), json!([{"id": "c1"}])),
            counted(json!([]), 1),
        ),
        // A release that counts nothing, and one that says half of it.
        ("no count", hook("Stop", json!({})), Some(Held::NotCounted)),
        (
            "half a count",
            hook("Stop", json!({"background_tasks": []})),
            Some(Held::NotCounted),
        ),
        (
            "a turn that failed",
            hook("StopFailure", json!({"error": "rate_limit"})),
            Some(Held::NotCounted),
        ),
        (
            "a turn that was stopped",
            interrupts(),
            Some(Held::NotCounted),
        ),
    ] {
        let held = held(&[(10, end)]);
        rows.row(name, held.as_ref(), expected.as_ref());
    }
    rows.row("no end", held(&[]).as_ref(), Some(&Held::Works));
    // What a hook tells behind the end and what is no work leaves the session free, and a prompt does not.
    let compacts = (11, hook("PostCompact", json!({"trigger": "manual"})));
    let prompts = (
        11,
        in_turn("p2", hook("UserPromptSubmit", json!({"prompt": "Go on."}))),
    );
    let late = (9, calls("Bash", "t1"));
    for (name, more, expected) in [
        ("compacted after the end", compacts, None),
        ("a late call of before the end", late, None),
        ("a prompt after the end", prompts, Some(Held::Works)),
    ] {
        let held = held(&[(10, stops()), more]);
        rows.row(name, held.as_ref(), expected.as_ref());
    }
}

/// A prompt that came while a turn ran begins a turn of its own, and the end of the turn before it comes later by the
/// time of the hooks. A recorded session has this order with an interrupt. Such an end says nothing of the turn that
/// began last, whatever it counted.
#[test]
fn the_end_of_an_earlier_turn_does_not_free_the_later_one() {
    let mut rows = Rows::default();
    let prompts = || in_turn("p2", hook("UserPromptSubmit", json!({"prompt": "Go on."})));
    let interrupts = || hook("Interrupt", json!({"source": "user", "reason": "stop"}));
    for (name, first) in [("a stop", stops()), ("an interrupt", interrupts())] {
        let mut hooks = vec![(10, prompts()), (12, first)];
        let goes_on = held(&hooks);
        rows.row(name, goes_on.as_ref(), Some(&Held::NoEnd));
        hooks.push((20, in_turn("p2", stops())));
        let both = held(&hooks);
        rows.row(&format!("{name}, and its own end"), both.as_ref(), None);
    }
    // The end of the first turn never came: the harness counted at the end of the one that began last.
    let one = [(10, prompts()), (20, in_turn("p2", stops()))];
    rows.row("an end that was lost", held(&one).as_ref(), None);
    // A prompt that a hook of the person's blocked has no end, and holds until the end of the next turn.
    for (name, blocked, expected) in [("in a turn", 9, Held::NoEnd), ("after it", 11, Held::Works)]
    {
        let mut hooks = vec![(blocked, prompts()), (10, stops())];
        hooks.sort_by_key(|(second, _)| *second);
        let waits = held(&hooks);
        rows.row(
            &format!("a blocked prompt {name}"),
            waits.as_ref(),
            Some(&expected),
        );
        hooks.push((20, in_turn("p3", prompts())));
        hooks.push((21, in_turn("p3", stops())));
        let next = held(&hooks);
        rows.row(
            &format!("a blocked prompt {name}, and the next turn"),
            next.as_ref(),
            None,
        );
    }
}

/// The harness moves a call of a server that takes two minutes to the background, and nobody has seen yet that it
/// says so. So the session is free only where the hooks say that the call was shorter or never ran: a
/// call that no hook ended looks as one that somebody refused, since the adapter closes both at the end of the
/// turn. What the harness reports of its time decides, and the times of the two hooks only where it reports none.
#[test]
fn a_call_of_a_server_holds_its_session_unless_the_hooks_say_that_it_was_short() {
    let mut rows = Rows::default();
    let call = || calls(SERVED, "t1");
    let asks = || {
        let keys = json!({"tool_name": SERVED, "tool_input": {}});
        hook("PermissionRequest", keys)
    };
    let silent = || served_for(Value::Null);
    let end = |name: &str| of_call(name, SERVED, "t1");
    let mut stopped = end("PostToolUseFailure");
    stopped["is_interrupt"] = json!(true);
    let interrupts = |reason: &str| hook("Interrupt", json!({"source": "user", "reason": reason}));
    let goes_on = || hook("UserPromptSubmit", json!({"prompt": "Go on."}));
    let runs_on = left(SERVED);
    for (name, hooks, expected) in [
        ("short", vec![(10, call()), (119, silent())], None),
        (
            "nearly two minutes, since the hook of the call came late",
            vec![(10, call()), (120, silent())],
            runs_on.clone(),
        ),
        (
            "ten minutes, and nobody says how long it ran",
            vec![(10, call()), (610, silent())],
            runs_on.clone(),
        ),
        // The hook writes the yes with the end of the call, and the harness reports a time that leaves the wait out,
        // as it leaves out the hooks before the call.
        (
            "ten minutes for a yes, and then short",
            vec![(10, call()), (11, asks()), (610, served_for(37))],
            None,
        ),
        (
            "ten minutes for a yes, and then two minutes",
            vec![(10, call()), (11, asks()), (610, served_for(120_000))],
            runs_on.clone(),
        ),
        (
            "ten minutes for something else, and then short",
            vec![(10, call()), (610, served_for(109_999))],
            None,
        ),
        (
            "ten minutes for something else, and then nearly two minutes",
            vec![(10, call()), (610, served_for(110_000))],
            runs_on.clone(),
        ),
        (
            "short by the hooks, and two minutes by the report",
            vec![(10, call()), (12, served_for(120_000))],
            runs_on.clone(),
        ),
        (
            "an end of before the call",
            vec![(10, silent()), (20, call())],
            runs_on.clone(),
        ),
        (
            "an end of before the call, and short by the report",
            vec![(10, ran(SERVED, "t1")), (20, call())],
            None,
        ),
        // The end of its turn was lost as well, so nothing closed the call.
        (
            "no end in the log",
            vec![
                (10, call()),
                (12, in_turn("p2", goes_on())),
                (13, in_turn("p2", stops())),
            ],
            runs_on.clone(),
        ),
        ("no end", vec![(10, call())], runs_on.clone()),
        (
            "no end that a hook told, after a question",
            vec![(10, call()), (11, asks())],
            runs_on.clone(),
        ),
        (
            "no call that a hook told",
            vec![(11, silent())],
            runs_on.clone(),
        ),
        (
            "refused by the harness",
            vec![(10, call()), (300, end("PermissionDenied"))],
            None,
        ),
        (
            "failed at once",
            vec![(10, call()), (11, end("PostToolUseFailure"))],
            None,
        ),
        ("stopped at once", vec![(10, call()), (11, stopped)], None),
        // Of two beside each other each one counts.
        (
            "one of two without an end",
            vec![
                (10, call()),
                (11, calls(SERVED, "t2")),
                (12, ran(SERVED, "t2")),
            ],
            runs_on.clone(),
        ),
        (
            "two short ones",
            vec![
                (10, call()),
                (11, calls(SERVED, "t2")),
                (12, ran(SERVED, "t1")),
                (13, ran(SERVED, "t2")),
            ],
            None,
        ),
        // An interrupt closes what stands as well, and the end of the next turn says nothing of that call.
        (
            "in a turn that was interrupted",
            vec![
                (10, call()),
                (11, interrupts("stop")),
                (12, in_turn("p2", goes_on())),
                (13, in_turn("p2", stops())),
            ],
            runs_on.clone(),
        ),
        (
            "refused in the terminal, as the interrupt says",
            vec![
                (10, call()),
                (11, asks()),
                (12, interrupts("permission_denied")),
                (13, in_turn("p2", goes_on())),
                (14, in_turn("p2", stops())),
            ],
            runs_on.clone(),
        ),
    ] {
        let mut hooks = hooks;
        if hooks
            .iter()
            .all(|(_, input)| input["hook_event_name"] != "Stop")
        {
            hooks.push((620, stops()));
        }
        let held = held(&hooks);
        rows.row(name, held.as_ref(), expected.as_ref());
    }
    // The hook of the call reaches Hive after that of the end of its turn.
    let late = [(620, stops()), (10, call())];
    rows.row("a late hook", held(&late).as_ref(), runs_on.as_ref());
}

/// What ran in a process is gone with it, as the harness's pages say: it starts neither a command nor a watch again when
/// a session goes on. A prompt that waits for its time it gives back.
#[test]
fn what_a_session_had_ends_with_its_process_but_for_a_prompt_that_waits() {
    let mut rows = Rows::default();
    let goes_on = |turn: &str| in_turn(turn, hook("UserPromptSubmit", json!({"prompt": "Go on."})));
    let closes = || (20, hook("SessionEnd", json!({"reason": "other"})));
    let resumes = || (100, hook("SessionStart", json!({"source": "resume"})));
    let again = || [(101, goes_on("p2")), (110, in_turn("p2", stops()))];
    let alarm = || stops_with(json!([]), json!([{"id": "c1"}]));
    let calls_one = || (10, calls("Workflow", "t1"));
    for (name, hooks, expected) in [
        (
            "a call of before",
            [
                &[calls_one(), (15, stops()), closes(), resumes()][..],
                &again(),
            ]
            .concat(),
            None,
        ),
        (
            "nobody saw the end of the process",
            [&[calls_one(), (15, stops()), resumes()][..], &again()].concat(),
            Some(Held::Processes(2)),
        ),
        (
            "an alarm of before, and no turn since",
            vec![(15, alarm()), closes(), resumes()],
            counted(json!([]), 1),
        ),
        (
            "an alarm of before, and a turn since",
            [&[(15, alarm()), closes(), resumes()][..], &again()].concat(),
            None,
        ),
    ] {
        rows.row(name, held(&hooks).as_ref(), expected.as_ref());
    }
}

/// One hook tells of a session of which the log holds nothing, as one that began before Hive was set up. That is one
/// process, though the log has a start and a return of it.
#[test]
fn a_session_that_is_first_seen_as_it_goes_on_has_one_process() {
    let mut hub = hub_with(7, |parts, _| Hub::new(parts));
    let resumes = hook("SessionStart", json!({"source": "resume"}));
    let prompt = hook("UserPromptSubmit", json!({"prompt": "Go on."}));
    give(&mut hub, &[(0, resumes), (1, prompt), (10, stops())]);
    let (inside, life) = read(&hub);
    assert_eq!(inside.held(&life, &Word::Rests), None);
}

/// A worker that the run tree holds as one that goes on holds its session until a hook tells of its end, its process
/// ends, or a turn ended since and nothing says that it goes on: an interrupt ends a worker, and no hook tells of it.
/// Each row says what holds the session where its harness says that it rests, and where nobody says it.
#[test]
fn a_worker_holds_its_session_until_it_or_its_process_ends() {
    let mut rows = Rows::default();
    let starts = |second| (second, by_a_worker(hook("SubagentStart", json!({}))));
    let ends = |second| (second, by_a_worker(hook("SubagentStop", json!({}))));
    let closes = (20, hook("SessionEnd", json!({"reason": "other"})));
    let resumes = (100, hook("SessionStart", json!({"source": "resume"})));
    let prompt = in_turn("p2", hook("UserPromptSubmit", json!({"prompt": "Go on."})));
    let next = [(101, prompt), (110, in_turn("p2", stops()))];
    let counts = || {
        let worker = json!([{"id": "a11", "type": "subagent", "status": "running"}]);
        stops_with(worker, json!([]))
    };
    let (stopped, counted) = ((15, interrupts()), (15, counts()));
    let gone = [&[starts(10), counted.clone(), closes, resumes][..], &next].concat();
    let interrupted = [&[starts(10), stopped.clone()][..], &next].concat();
    let works_on = [&next[..1], &[(110, in_turn("p2", counts()))]].concat();
    let works_on = [&[starts(10), counted.clone()][..], &works_on].concat();
    let worker = Some(Held::Workers(1));
    let nobody_says = Word::Not {
        why: "is none of Hive's".to_owned(),
        beside: Beside::Unknown,
    };
    let unsaid = Some(Held::Said("is none of Hive's".to_owned(), Beside::Unknown));
    for (name, hooks, where_it_rests, where_nobody_says) in [
        (
            "began behind the end of the turn",
            vec![(10, stops()), starts(12)],
            &worker,
            &worker,
        ),
        // The harness says that it rests, so the worker that it counted then is over.
        (
            "counted at the end",
            vec![starts(10), counted],
            &None,
            &worker,
        ),
        ("counted at the next end as well", works_on, &None, &worker),
        (
            "done",
            vec![starts(10), ends(12), (15, stops())],
            &None,
            &unsaid,
        ),
        ("gone with its process", gone, &None, &unsaid),
        (
            "the turn was stopped",
            vec![starts(10), stopped],
            &Some(Held::NotCounted),
            &worker,
        ),
        (
            "the turn was stopped, and the next one ended",
            interrupted,
            &None,
            &unsaid,
        ),
    ] {
        let (inside, life) = read(&told(&hooks));
        for (word, expected) in [
            (&Word::Rests, where_it_rests),
            (&nobody_says, where_nobody_says),
        ] {
            let held = inside.held(&life, word);
            rows.row(
                &format!("{name}, {word:?}"),
                held.as_ref(),
                expected.as_ref(),
            );
        }
    }
}

/// Hive's own jobs look at a session that rests, and the timers that they set stand in its log. Neither they nor
/// their firing take it from policy: the job that hands it off asks whether it is free.
#[test]
fn the_timers_of_hive_leave_a_session_that_rests_free() {
    let home = Home::new("rotation-read-jobs").expect("a home");
    let jobs = "[handoff]\non = true\nidle = \"4m\"\n";
    std::fs::write(home.folder().join("jobs.toml"), jobs).expect("the home takes a file");
    let texts = told(&[(10, stops())]).texts();
    let one = |key: &str| {
        let mut events = texts.iter().map(|text| {
            let event: Value = serde_json::from_str(text).expect("an event is JSON");
            event[key].clone()
        });
        events.find(|value| !value.is_null()).expect("a value")
    };
    let session: SessionId = serde_json::from_value(one("session")).expect("a session");
    let node: NodeId = serde_json::from_value(one("node")).expect("a node");
    let id = StoreId::new(Draw::given(at(0), [5; RANDOM_BYTES]));
    let mut store = MemoryStore::new(id);
    store.append(texts).expect("the store in memory appends");
    let mut scheduler = Scheduler::open(home.folder(), at(0), node);
    assert!(scheduler.unread().is_none(), "the file of the jobs reads");
    let (clock, entropy) = (SimulatedClock::new(at(12)), SeededEntropy::new(3));
    let mut written = BTreeSet::new();
    for now in [12, 130, 260, 1_500, 3_000, 4_000] {
        let mut seen = Followers::new();
        seen.add(Tree::default()).expect("one tree");
        seen.add(Activity::default()).expect("one activity");
        seen.add(Inbox::new()).expect("one inbox");
        seen.add(Cost::new(bench::prices(Timestamp::MIN), Zone::utc()))
            .expect("one cost");
        follow(&mut seen).expect("what the scheduler reads");
        seen.rebuild(&store.reader()).expect("the store reads");
        let book = seen.get::<Book>().expect("a book");
        let looked = scheduler.look(book, &seen, at(now), (&clock, &entropy));
        let looked = looked.expect("the scheduler looks");
        let mut keeps = |scheduler: &mut Scheduler, texts: Vec<String>| {
            for text in &texts {
                let event: Value = serde_json::from_str(text).expect("an event is JSON");
                if event["session"] == json!(session) {
                    written.extend(event["kind"].as_str().map(str::to_owned));
                }
            }
            let appended = store.append(texts).expect("the store in memory appends");
            let kept = scheduler.written(Ok(appended));
            kept.expect("the scheduler goes on");
        };
        for pending in looked.batches {
            keeps(&mut scheduler, pending.batch.texts);
        }
        // The handoff itself is asked for outside, and nothing writes one here.
        for outside in looked.outside {
            let said = answer(&outside.ask, &NotJoined);
            let done = scheduler.finish(outside, said, &seen, at(now));
            let done = done.expect("the scheduler takes the answer");
            keeps(&mut scheduler, done.batch.texts);
        }
        let (inside, life) = read_store(&store, session);
        assert_eq!(inside.held(&life, &Word::Rests), None, "at {now}");
    }
    assert!(
        written.contains("timer.set") && written.contains("timer.fired"),
        "{written:?}"
    );
}

/// The names of the tools that this value of a recording calls or offers.
fn tools_in(value: &Value, under: &str, names: &mut BTreeSet<String>) {
    let mut add = |name: &Value| names.extend(name.as_str().map(str::to_owned));
    match value {
        Value::Array(all) => {
            for one in all {
                if under == "tools" {
                    add(one);
                    add(&one["name"]);
                }
            }
            all.iter().for_each(|one| tools_in(one, "", names));
        }
        Value::Object(keys) => {
            if value["type"] == "tool_use" {
                add(&value["name"]);
            }
            if value["hook_event_name"].is_string() {
                add(&value["tool_name"]);
            }
            keys.iter().for_each(|(key, one)| tools_in(one, key, names));
        }
        _ => {}
    }
}

/// Every file under this folder.
fn files(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder reads") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files(&path, all);
        } else {
            all.push(path);
        }
    }
}

/// Every tool that a recording of the harness calls is known here, and of those that it only offers these are not.
/// So a tool that a new recording brings is seen, and somebody says on which list it belongs.
#[test]
fn a_tool_that_a_recording_names_is_on_a_list_or_named_here() {
    let mut all = Vec::new();
    let recordings = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hive-claude/fixtures");
    files(&recordings, &mut all);
    let mut names = BTreeSet::new();
    for path in &all {
        let lines = path.extension().is_some_and(|ending| ending == "jsonl");
        if !lines && path.extension().is_none_or(|ending| ending != "json") {
            continue;
        }
        let text = std::fs::read_to_string(path).expect("a recording is text");
        let values = serde_json::Deserializer::from_str(&text).into_iter::<Value>();
        for value in values {
            let value = value.unwrap_or_else(|why| panic!("{}: {why}", path.display()));
            tools_in(&value, "", &mut names);
        }
    }
    assert!(
        names.contains("Bash") && names.contains("Workflow"),
        "{names:?}"
    );
    let not_known: Vec<&str> = (names.iter().map(String::as_str))
        .filter(|name| {
            let hooks = [
                (10, calls(name, "t1")),
                (11, ran(name, "t1")),
                (12, stops()),
            ];
            held(&hooks).is_some()
        })
        .collect();
    assert_eq!(
        not_known,
        ["DeferredToolPlaceholder", "Workflow", "advisor"]
    );
}

/// The turn of a session waits for the permission that its harness asks for.
#[test]
fn a_session_that_waits_for_a_permission_is_not_free() {
    let keys = json!({"tool_name": "Bash", "tool_input": {}});
    let asked = [
        (10, calls("Bash", "t1")),
        (11, hook("PermissionRequest", keys)),
    ];
    assert_eq!(held(&asked), Some(Held::Asks));
}

/// The live sittings of Claude Code 2.1.354 in which the end of a turn or the word `idle` lied, with invented lines:
/// the hooks of the session and the lines of its stream, in the order in which they came. The session is free at the
/// last step of each alone.
#[test]
fn a_session_is_free_where_its_hooks_and_its_stream_say_so_together() {
    enum Came {
        Hook(Value),
        Line(Value),
    }
    use Came::{Hook, Line};
    let system = |subtype: &str, more: Value| {
        let mut line =
            json!({"type": "system", "subtype": subtype, "session_id": "s", "uuid": "u"});
        for (key, value) in more.as_object().expect("keys") {
            line[key] = value.clone();
        }
        Line(line)
    };
    let state = |state: &str| system("session_state_changed", json!({"state": state}));
    let begins = |id: &str| system("hook_started", json!({"hook_id": id, "hook_event": "Stop"}));
    // A hook that refuses the end of a turn, and one that wakes the agent, end with the code 2.
    let ends = |id: &str, outcome: &str| {
        let code = if outcome == "error" { 2 } else { 0 };
        let keys =
            json!({"hook_id": id, "hook_event": "Stop", "outcome": outcome, "exit_code": code});
        system("hook_response", keys)
    };
    let set = |types: &[&str]| {
        let tasks: Vec<Value> = types
            .iter()
            .map(|kind| json!({"task_type": kind}))
            .collect();
        system("background_tasks_changed", json!({"tasks": tasks}))
    };
    let result = || Line(json!({"type": "result", "subtype": "success"}));
    let stops = || Hook(stops());
    let counts = |kinds: &[&str]| {
        let background = kinds
            .iter()
            .map(|kind| json!({"id": kind, "type": kind, "status": "running"}));
        Hook(stops_with(background.collect(), json!([])))
    };
    let prompts = |turn: &str| {
        Hook(in_turn(
            turn,
            hook("UserPromptSubmit", json!({"prompt": "Go on."})),
        ))
    };
    let worker = || Hook(by_a_worker(hook("SubagentStart", json!({}))));
    let of_next = |came: Came| match came {
        Hook(input) => Hook(in_turn("p2", input)),
        line => line,
    };
    let sittings = [
        // A hook at the end refuses it after twenty seconds, and the next one lets it pass after eight.
        (
            "a slow hook at the end of the turn",
            vec![
                state("running"),
                begins("h1"),
                stops(),
                ends("h1", "error"),
                begins("h2"),
                stops(),
                ends("h2", "success"),
                result(),
                state("idle"),
            ],
        ),
        // The command goes on behind the end of the turn and behind the `idle`, and its own end wakes the agent.
        (
            "a command and a worker in the background",
            vec![
                state("running"),
                set(&["local_bash"]),
                set(&["local_bash", "local_agent"]),
                begins("h1"),
                counts(&["shell", "subagent"]),
                ends("h1", "success"),
                result(),
                set(&["local_bash"]),
                counts(&["shell"]),
                result(),
                state("idle"),
                set(&[]),
                state("running"),
                prompts("p2"),
                of_next(stops()),
                result(),
                state("idle"),
            ],
        ),
        // An interrupt ends the worker as well, and no hook tells of that. It counts nothing either, so the session is
        // free at the end of the next turn.
        (
            "an interrupt while the turn waits for a worker",
            vec![
                state("running"),
                worker(),
                Hook(interrupts()),
                result(),
                state("idle"),
                state("running"),
                prompts("p2"),
                begins("h1"),
                of_next(stops()),
                ends("h1", "success"),
                result(),
                state("idle"),
            ],
        ),
        (
            "an interrupt while a worker runs in the background",
            vec![
                state("running"),
                set(&["local_agent"]),
                worker(),
                Hook(interrupts()),
                set(&[]),
                result(),
                state("idle"),
                state("running"),
                prompts("p2"),
                begins("h1"),
                of_next(stops()),
                ends("h1", "success"),
                result(),
                state("idle"),
            ],
        ),
        // The turn does not wait for the hook, which runs on behind the `idle` and wakes the agent.
        (
            "a hook that wakes the agent",
            vec![
                state("running"),
                begins("h1"),
                ends("h1", "success"),
                begins("h2"),
                stops(),
                result(),
                state("idle"),
                ends("h2", "error"),
                state("running"),
                prompts("p2"),
                of_next(stops()),
                result(),
                state("idle"),
            ],
        ),
    ];
    let version = HarnessVersion::from_reported(SAYS[0]).expect("a version");
    for (name, came) in sittings {
        let (mut rest, mut hooks, last) = (Rest::default(), Vec::new(), came.len() - 1);
        let mut free = Vec::new();
        for (nth, (second, came)) in (10..).zip(came).enumerate() {
            // By the clock of Hive each line comes a minute after the one before, so what ended wakes nobody by then.
            let now = Some(at(second * 60));
            match came {
                Hook(input) => hooks.push((second, input)),
                Line(line) => rest.take(line.to_string().as_bytes(), || now),
            }
            let (inside, life) = read(&told(&hooks));
            if inside
                .held(&life, &word(rest.busy(Some(&version), now), false))
                .is_none()
            {
                free.push(nth);
            }
        }
        assert_eq!(free, [last], "{name}");
    }
}
