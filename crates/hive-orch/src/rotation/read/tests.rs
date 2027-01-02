use core::num::NonZeroUsize;

use hive_core::clock::Draw;
use hive_core::id::RANDOM_BYTES;
use hive_core::time::Timestamp;
use hive_store::contract::{
    Entry, MemoryStore, Reader as _, Scope, Store as _, StoreId, Writer as _,
};
use hive_store::log::follow::Followers;
use hive_store::projections::tree::activity::Idle;
use hive_testkit::golden::samples::Sample;
use serde_json::{Value, json};

use super::*;

/// The person of the log.
const PERSON: &str = "01b8eef3-1bc0-7e57-85e9-7d3ce5fec036";

fn time(text: &str) -> Timestamp {
    format!("2030-01-09T{text}.000Z").parse().expect("a time")
}

/// The events of the sample `cache` up to `until`: one session that Hive launched, whose turn ends at
/// 10:02:30.
fn events(until: &str) -> Vec<Value> {
    let until = time(until);
    let texts = Sample::Cache.read().expect("the sample reads").texts;
    texts
        .iter()
        .map(|text| serde_json::from_str(text).expect("an event is JSON"))
        .filter(|event: &Value| {
            let at: Timestamp = serde_json::from_value(event["at"].clone()).expect("a time");
            at <= until
        })
        .collect()
}

/// The session of these events.
fn session(events: &[Value]) -> SessionId {
    let named = |event: &Value| serde_json::from_value(event["session"].clone()).ok();
    events.iter().find_map(named).expect("a session")
}

/// A store that holds these events, as they come.
fn store(events: &[Value]) -> MemoryStore {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(
        time("10:00:00"),
        [5; RANDOM_BYTES],
    )));
    store
        .append(events.iter().map(Value::to_string).collect())
        .expect("the store in memory appends");
    store
}

/// What runs in the session of these events, as the tree and the inbox say it.
fn of(events: &[Value]) -> Option<Inside> {
    let store = store(events);
    let mut seen = Followers::new();
    seen.add(Tree::default()).expect("one tree");
    seen.add(Activity::default()).expect("one activity");
    seen.add(Inbox::new()).expect("one inbox");
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    let session = session(events);
    let (tree, activity) = (seen.get::<Tree>(), seen.get::<Activity>());
    inside(
        session,
        tree.expect("a tree"),
        activity.expect("activity"),
        seen.get::<Inbox>().expect("an inbox"),
    )
}

/// What a session does whose tree holds these events.
fn does(events: &[Value]) -> Doing {
    of(events).expect("the tree holds the session").doing
}

/// What the log says of the life of the session of these events.
fn life(events: &[Value]) -> Life {
    let mut life = Life::default();
    takes(&mut life, events);
    life
}

/// Has `life` take these events.
fn takes(life: &mut Life, events: &[Value]) {
    let page = store(events)
        .reader()
        .read(
            &Scope::Session(session(events)),
            None,
            NonZeroUsize::new(1_000).expect("not zero"),
        )
        .expect("the store in memory reads");
    assert!(!page.more);
    for entry in &page.entries {
        if let Entry::Event(event) = entry {
            life.take(event);
        }
    }
}

/// These events, whose last one ends a turn, with this in the place of what its harness counted.
fn counting(mut events: Vec<Value>, goes_on: Value) -> Vec<Value> {
    let end = events.last_mut().expect("an event");
    assert_eq!(end["kind"], "turn.ended");
    end["version"] = json!(2);
    end["data"] = json!({"cause": {"kind": "finished"}, "goes_on": goes_on});
    events
}

/// A session whose last turn ended at 10:02:30 with a count of nothing.
fn rests() -> Vec<Value> {
    counting(
        events("10:02:30"),
        json!({"background": [], "timed_prompts": 0}),
    )
}

/// An event like `like`, of another kind, at another time and with other data.
fn another(like: &Value, id: u8, at: &str, kind: &str, data: Value) -> Value {
    let mut event = like.clone();
    event["id"] = json!(format!("01b9061f-0000-7000-8000-0000000000{id:02}"));
    event["at"] = json!(format!("2030-01-09T{at}.000Z"));
    event["turn"] = Value::Null;
    event["kind"] = json!(kind);
    event["version"] = json!(1);
    event["data"] = data;
    event
}

/// The start of an agent under `parent`, hosted so.
fn started(parent: &Value, hosting: &str) -> Value {
    json!({
        "parent": parent, "step": null, "template": null, "name": "counter-1", "role": null,
        "hosting": hosting, "brief": null, "worker": null,
    })
}

/// What holds a session of which the log has these events and the harness says that it rests.
fn held(events: &[Value]) -> Option<Held> {
    Inside::NOTHING.held(&life(events), &Word::Rests)
}

/// The events of a session that rests, and these before the end of its turn.
fn rests_with(more: &[Value]) -> Vec<Value> {
    let mut events = rests();
    let end = events.pop().expect("an end");
    [&events, more, &[end]].concat()
}

/// The events of a session that rests, and these behind them.
fn rests_and(more: &[Value]) -> Vec<Value> {
    [rests(), more.to_vec()].concat()
}

/// An event of the session of `rests`, in the turn `turn` of it, where 0 is the one that it had.
fn in_turn(turn: u8, id: u8, at: &str, kind: &str, data: Value) -> Value {
    let end = rests().pop().expect("an end");
    let mut event = another(&end, id, at, kind, data);
    event["turn"] = match turn {
        0 => end["turn"].clone(),
        turn => json!(format!("01b9061f-0000-7000-8000-0000000001{turn:02}")),
    };
    event
}

fn begins(turn: u8, id: u8, at: &str) -> Value {
    in_turn(turn, id, at, "turn.started", json!({"harness_id": null}))
}

fn calls(turn: u8, id: u8, at: &str, tool: &str) -> Value {
    let call = json!({"harness_id": format!("toolu_{id}"), "tool": tool, "class": null});
    in_turn(turn, id, at, "tool.called", call)
}

fn finishes(turn: u8, id: u8, at: &str, outcome: &str) -> Value {
    let end = json!({"harness_id": format!("toolu_{id}"), "tool": "Bash", "outcome": outcome});
    in_turn(turn, id, at, "tool.finished", end)
}

fn decides(turn: u8, id: u8, at: &str, verdict: &str) -> Value {
    let decided = json!({"harness_id": format!("toolu_{id}"), "tool": "Bash", "verdict": verdict});
    in_turn(turn, id, at, "permission.decided", decided)
}

/// The end of a turn with this count, or with none.
fn ends(turn: u8, id: u8, at: &str, goes_on: Value) -> Value {
    let finished = json!({"cause": {"kind": "finished"}});
    let mut end = in_turn(turn, id, at, "turn.ended", finished);
    if !goes_on.is_null() {
        end["version"] = json!(2);
        end["data"]["goes_on"] = goes_on;
    }
    end
}

/// A count of this work in the background and of so many prompts that wait.
fn count(kinds: &[&str], timed_prompts: u64) -> Value {
    let background: Vec<Value> = (kinds.iter())
        .map(|kind| json!({"kind": kind, "count": 1}))
        .collect();
    json!({"background": background, "timed_prompts": timed_prompts})
}

fn nothing() -> Value {
    count(&[], 0)
}

fn counted(kinds: &[&str], timed_prompts: u64) -> Option<Held> {
    let counted = serde_json::from_value(count(kinds, timed_prompts));
    Some(Held::Counted(counted.expect("a count")))
}

fn left(tool: &str) -> Option<Held> {
    Some(Held::Left(
        ExternalId::try_from(tool.to_owned()).expect("a name"),
    ))
}

/// The turn of `rests` ended at 10:02:30 and its harness counted nothing. Each row says what came behind that end in
/// the order of the log, and what holds the session then, while its harness says that it rests.
#[test]
fn the_last_turn_has_to_have_an_end_that_counted_no_prompt() {
    let end = "10:02:30";
    for (name, more, expected) in [
        ("nothing", vec![], None),
        // Work in the turn that ended.
        (
            "a call behind its end",
            vec![calls(0, 20, "10:02:40", "Bash")],
            Some(Held::NoEnd),
        ),
        (
            "a call at the time of its end",
            vec![calls(0, 20, end, "Bash")],
            Some(Held::NoEnd),
        ),
        (
            "what its end closed",
            vec![
                decides(0, 20, end, "deny"),
                finishes(0, 21, end, "refused"),
                finishes(0, 22, end, "interrupted"),
            ],
            None,
        ),
        (
            "a no behind its end",
            vec![decides(0, 20, "10:02:31", "deny")],
            Some(Held::NoEnd),
        ),
        (
            "a yes at the time of its end",
            vec![decides(0, 20, end, "allow")],
            Some(Held::NoEnd),
        ),
        (
            "a call that ran to its end at the time of its end",
            vec![finishes(0, 20, end, "ok")],
            Some(Held::NoEnd),
        ),
        (
            "what the end of another turn closed",
            vec![finishes(1, 20, end, "refused")],
            Some(Held::NoEnd),
        ),
        (
            "a hook from before its end that came late",
            vec![calls(0, 20, "10:02:20", "Bash")],
            None,
        ),
        (
            "a call behind its end, and a second end",
            vec![
                calls(0, 20, "10:02:40", "Bash"),
                ends(0, 21, "10:02:50", nothing()),
            ],
            None,
        ),
        (
            "a second end from before the work that the log has",
            vec![
                calls(0, 20, "10:02:40", "Bash"),
                ends(0, 21, "10:02:35", nothing()),
            ],
            Some(Held::NoEnd),
        ),
        // Another turn.
        (
            "the next turn begins",
            vec![begins(1, 20, "10:05:00")],
            Some(Held::NoEnd),
        ),
        (
            "a turn of which the log has a call alone",
            vec![calls(1, 20, "10:05:00", "Bash")],
            Some(Held::NoEnd),
        ),
        (
            "the next turn ends",
            vec![
                begins(1, 20, "10:05:00"),
                ends(1, 21, "10:06:00", nothing()),
            ],
            None,
        ),
        (
            "the next turn ends and nobody counted",
            vec![
                begins(1, 20, "10:05:00"),
                ends(1, 21, "10:06:00", Value::Null),
            ],
            Some(Held::NotCounted),
        ),
        (
            "the next turn ends and a prompt waits",
            vec![
                begins(1, 20, "10:05:00"),
                ends(1, 21, "10:06:00", count(&[], 1)),
            ],
            counted(&[], 1),
        ),
        (
            "the turn before the last one left a prompt that is gone by now",
            vec![
                begins(1, 20, "10:05:00"),
                ends(1, 21, "10:06:00", count(&[], 1)),
                begins(2, 22, "10:07:00"),
                ends(2, 23, "10:08:00", nothing()),
            ],
            None,
        ),
        // The place in the log and the time say another turn is the last one: both have to be over.
        (
            "a turn of an earlier time begins",
            vec![begins(1, 20, "10:01:00")],
            Some(Held::NoEnd),
        ),
        (
            "a turn of an earlier time ends",
            vec![
                begins(1, 20, "10:01:00"),
                ends(1, 21, "10:01:30", nothing()),
            ],
            None,
        ),
        (
            "a turn of an earlier time ends and a prompt waits",
            vec![
                begins(1, 20, "10:01:00"),
                ends(1, 21, "10:01:30", count(&[], 1)),
            ],
            counted(&[], 1),
        ),
        (
            "a prompt waits by the turn of the last time",
            vec![
                begins(1, 20, "10:05:00"),
                ends(1, 21, "10:06:00", count(&[], 1)),
                begins(2, 22, "10:01:00"),
                ends(2, 23, "10:01:30", nothing()),
            ],
            counted(&[], 1),
        ),
        (
            "the end of a turn alone makes it the one of the last time",
            vec![
                begins(1, 20, "10:05:00"),
                begins(2, 21, "10:06:00"),
                ends(2, 22, "10:07:00", nothing()),
                ends(1, 23, "10:08:00", count(&[], 1)),
            ],
            counted(&[], 1),
        ),
        // The clock was set back behind the first turn, and a turn of before came late behind the second.
        (
            "a prompt waits by a turn that is the last one by no order alone",
            vec![
                begins(1, 20, "10:01:00"),
                ends(1, 21, "10:01:30", count(&[], 1)),
                begins(2, 22, "10:00:30"),
                ends(2, 23, "10:00:40", nothing()),
            ],
            counted(&[], 1),
        ),
        // Two ends of one turn.
        (
            "a later end counts a prompt",
            vec![ends(0, 20, "10:02:40", count(&[], 1))],
            counted(&[], 1),
        ),
        (
            "a later end counts none any more",
            vec![
                ends(0, 20, "10:02:40", count(&[], 1)),
                ends(0, 21, "10:02:50", nothing()),
            ],
            None,
        ),
        (
            "an end of an earlier time counts a prompt",
            vec![ends(0, 20, "10:02:20", count(&[], 1))],
            counted(&[], 1),
        ),
        (
            "an end of the same time counts a prompt",
            vec![ends(0, 20, end, count(&[], 1))],
            counted(&[], 1),
        ),
        (
            "an end of the same time counts none any more",
            vec![
                ends(0, 20, "10:02:40", count(&[], 1)),
                ends(0, 21, "10:02:40", nothing()),
            ],
            counted(&[], 1),
        ),
        (
            "an end of an earlier time does not count",
            vec![ends(0, 20, "10:02:20", Value::Null)],
            Some(Held::NotCounted),
        ),
        (
            "an end of an earlier time counts other work",
            vec![
                ends(0, 20, "10:02:40", count(&["command"], 0)),
                ends(0, 21, "10:02:35", count(&["workflow"], 0)),
            ],
            counted(&["workflow"], 0),
        ),
        (
            "an end of an earlier time counts fewer",
            vec![
                ends(0, 20, "10:02:40", count(&[], 2)),
                ends(0, 21, "10:02:35", count(&[], 1)),
            ],
            counted(&[], 2),
        ),
    ] {
        assert_eq!(held(&rests_and(&more)), expected, "{name}");
    }
    let mut starts = events("10:00:00");
    starts.retain(|event| event["turn"].is_null());
    assert_eq!(held(&starts), Some(Held::NotCounted), "no turn of it");
    let by_a_worker = |mut event: Value| {
        event["agent"] = json!("01b9061f-0000-7000-8000-0000000000aa");
        event
    };
    for event in [
        calls(1, 20, "10:05:00", "Bash"),
        ends(1, 20, "10:05:00", count(&[], 1)),
    ] {
        let more = [by_a_worker(event)];
        assert_eq!(
            held(&rests_and(&more)),
            None,
            "a worker has no turn of the session's"
        );
    }
}

/// Commands, workers and watches are in what the harness says now, so the count of a turn that ended before holds no
/// session that rests. Every other kind of work does, since nobody has seen the harness say it.
#[test]
fn work_of_a_kind_that_the_harness_was_not_seen_to_say_holds_the_session() {
    let after = |kinds: &[&str]| life(&rests_and(&[ends(0, 20, "10:02:40", count(kinds, 0))]));
    for kind in ["command", "worker", "monitor"] {
        let life = after(&[kind]);
        assert_eq!(Inside::NOTHING.held(&life, &Word::Rests), None, "{kind}");
        // Where nobody says what goes on now, the last count is what is known.
        assert_eq!(Inside::NOTHING.held(&life, &unheld()), counted(&[kind], 0));
    }
    for kind in [
        "workflow",
        "teammate",
        "cloud_session",
        "tool_task",
        "other",
    ] {
        let life = after(&["command", kind]);
        let held = Inside::NOTHING.held(&life, &Word::Rests);
        assert_eq!(held, counted(&[kind], 0), "{kind}");
    }
}

fn unheld() -> Word {
    Word::Not {
        why: "runs in no process of which Hive reads the output".to_owned(),
        beside: Beside::Unknown,
    }
}

/// The start of a process of the session, or its return, as a hook tells it.
fn opens(id: u8, at: &str, kind: &str) -> Value {
    let all = rests();
    let start = (all.iter()).find(|event| event["kind"] == "session.started");
    let start = start.expect("a start");
    if kind == "session.resumed" {
        return another(
            start,
            id,
            at,
            kind,
            json!({"rotation": null, "placement": null}),
        );
    }
    let mut again = start.clone();
    again["id"] = json!(format!("01b9061f-0000-7000-8000-0000000000{id:02}"));
    again["at"] = json!(format!("2030-01-09T{at}.000Z"));
    again
}

fn closes(id: u8, at: &str, cause: &str) -> Value {
    let end = rests().pop().expect("an end");
    let mut closed = another(
        &end,
        id,
        at,
        "session.ended",
        json!({"cause": {"kind": cause}}),
    );
    if ["stopped", "rotated"].contains(&cause) {
        closed["source"] = json!("hive");
        closed["actor"] = json!({"kind": "person", "person": PERSON});
    }
    closed
}

/// The return of a session that Hive writes: by somebody who asked for it, or after a stop that was not carried out.
fn hive_opens(id: u8, at: &str, asked: bool) -> Value {
    let mut event = opens(id, at, "session.resumed");
    event["source"] = json!("hive");
    event["actor"] = Value::Null;
    if asked {
        event["actor"] = json!({"kind": "person", "person": PERSON});
    }
    event
}

/// The word is that of one process, so a second one on the same session holds it. Each row says what came behind the
/// session of `rests`, which Hive launched and whose one process told of its start, before a turn that ends with a count
/// of nothing. The last entry is how many processes the log has then, where there is more than one.
#[test]
fn a_second_process_on_the_session_holds_it() {
    let resumes = |id, at| opens(id, at, "session.resumed");
    let starts = |id, at| opens(id, at, "session.started");
    for (name, more, processes) in [
        ("it goes on", vec![], 0),
        (
            "it is taken up beside the first",
            vec![resumes(20, "10:03:00")],
            2,
        ),
        (
            "it starts beside the first",
            vec![starts(20, "10:03:00")],
            2,
        ),
        (
            "it is taken up twice",
            vec![resumes(20, "10:03:00"), resumes(21, "10:03:10")],
            3,
        ),
        (
            "one of the two is closed",
            vec![resumes(20, "10:03:00"), closes(21, "10:03:10", "closed")],
            0,
        ),
        (
            "one is closed before the other begins",
            vec![closes(20, "10:03:00", "closed"), resumes(21, "10:03:10")],
            0,
        ),
        (
            "one crashes before the other begins",
            vec![closes(20, "10:03:00", "crashed"), resumes(21, "10:03:10")],
            0,
        ),
        (
            "one is killed before the other begins",
            vec![closes(20, "10:03:00", "killed"), resumes(21, "10:03:10")],
            0,
        ),
        // Hive presumes the first, and writes the others before it ends the process.
        (
            "one is lost",
            vec![closes(20, "10:03:00", "lost"), resumes(21, "10:03:10")],
            2,
        ),
        (
            "one is to stop",
            vec![closes(20, "10:03:00", "stopped"), resumes(21, "10:03:10")],
            2,
        ),
        (
            "one is to rotate",
            vec![closes(20, "10:03:00", "rotated"), resumes(21, "10:03:10")],
            2,
        ),
        (
            "an end that came late is that of the process before",
            vec![resumes(20, "10:03:10"), closes(21, "10:03:00", "closed")],
            2,
        ),
        (
            "an end at the time of the last start ends one",
            vec![resumes(20, "10:03:10"), closes(21, "10:03:10", "closed")],
            0,
        ),
        (
            "Hive has it go on in a new process",
            vec![
                resumes(20, "10:03:00"),
                hive_opens(21, "10:03:10", true),
                resumes(22, "10:03:11"),
            ],
            0,
        ),
        (
            "a stop was not carried out",
            vec![
                resumes(20, "10:03:00"),
                closes(21, "10:03:10", "stopped"),
                hive_opens(22, "10:03:11", false),
            ],
            2,
        ),
        (
            "one hook tells of a start and a return",
            vec![
                closes(20, "10:03:00", "closed"),
                starts(21, "10:03:10"),
                resumes(22, "10:03:10"),
            ],
            0,
        ),
        (
            "it is taken up twice behind a start that was closed at once",
            vec![
                closes(20, "10:03:00", "closed"),
                starts(21, "10:03:10"),
                closes(22, "10:03:10", "closed"),
                resumes(23, "10:03:10"),
                resumes(24, "10:03:11"),
            ],
            2,
        ),
        (
            "more ends than starts",
            vec![
                closes(20, "10:03:00", "closed"),
                closes(21, "10:03:01", "closed"),
                resumes(22, "10:03:10"),
                resumes(23, "10:03:11"),
            ],
            2,
        ),
    ] {
        let over = [
            begins(9, 90, "10:04:00"),
            ends(9, 91, "10:05:00", nothing()),
        ];
        let events = [rests_and(&more), over.to_vec()].concat();
        let expected = (processes > 1).then_some(Held::Processes(processes));
        let mut life = life(&events);
        assert_eq!(
            Inside::NOTHING.held(&life, &Word::Rests),
            expected,
            "{name}"
        );
        // An event can come again at a new place. It is the same start and the same end.
        takes(&mut life, &events);
        assert_eq!(
            Inside::NOTHING.held(&life, &Word::Rests),
            expected,
            "{name}, each of them twice"
        );
    }
}

/// What ran in a process is gone with it: a call, and a worker of which the run tree holds no end. Each row says what
/// came behind them, and whether they still hold the session then.
#[test]
fn what_ran_in_a_process_is_gone_with_it() {
    let workflow = || calls(0, 20, "10:02:00", "Workflow");
    let mut unnamed = calls(0, 21, "10:02:00", "McpEvents");
    unnamed["data"]["harness_id"] = Value::Null;
    let resumes = |id, at| opens(id, at, "session.resumed");
    for (name, more, is_gone) in [
        ("nothing", vec![], false),
        ("it is closed", vec![closes(30, "10:03:00", "closed")], true),
        (
            "it is presumed lost",
            vec![closes(30, "10:03:00", "lost")],
            false,
        ),
        (
            "it is to stop",
            vec![closes(30, "10:03:00", "stopped")],
            false,
        ),
        (
            "one of two processes is closed",
            vec![resumes(30, "10:02:50"), closes(31, "10:03:00", "closed")],
            false,
        ),
        (
            "Hive has it go on in a new process",
            vec![hive_opens(30, "10:03:00", true)],
            true,
        ),
        (
            "a stop was not carried out",
            vec![hive_opens(30, "10:03:00", false)],
            false,
        ),
    ] {
        for (call, tool) in [(workflow(), "Workflow"), (unnamed.clone(), "McpEvents")] {
            let events = [rests_and(&[call]), more.clone()].concat();
            let expected = if is_gone { None } else { left(tool) };
            assert_eq!(held(&events), expected, "{name}: {tool}");
        }
        let life = life(&rests_and(&more));
        let hosts = |began: &[&str]| Inside {
            workers: began.iter().map(|at| time(at)).collect(),
            ..Inside::NOTHING
        };
        let workers = |workers: usize| Some(Held::Workers(workers));
        for (began, goes_on) in [
            (&["10:02:40"][..], if is_gone { None } else { workers(1) }),
            (&["10:03:00"], if is_gone { None } else { workers(1) }),
            (&["10:03:01"], workers(1)),
            (
                &["10:02:40", "10:03:01"],
                workers(if is_gone { 1 } else { 2 }),
            ),
        ] {
            let held = hosts(began).held(&life, &Word::Rests);
            assert_eq!(held, goes_on, "{name}: {began:?}");
        }
    }
    // A prompt that waits for its time comes back with the session, as the harness's page says.
    let alarm = rests_and(&[
        ends(0, 20, "10:02:40", count(&[], 1)),
        closes(30, "10:03:00", "closed"),
        resumes(31, "10:03:10"),
    ]);
    assert_eq!(held(&alarm), counted(&[], 1));
}

/// No hook tells of a worker that an interrupt ended. One that began before the last end of a turn is over where the
/// harness says that the session rests, and where it counted no worker at that end. Each row says what came behind the
/// turn of `rests`, which ended at 10:02:30 with a count of nothing, when the worker began, and whether it is over where
/// the harness says that the session rests and where nobody says it.
#[test]
fn a_worker_from_before_the_last_end_is_over_where_nothing_says_that_it_goes_on() {
    let end = |goes_on| vec![ends(0, 20, "10:02:40", goes_on)];
    let set_back = || {
        vec![
            begins(1, 20, "10:01:00"),
            ends(1, 21, "10:01:30", nothing()),
        ]
    };
    let (before, both, neither) = ("10:02:00", (true, true), (false, false));
    for (name, more, began, expected) in [
        ("counted nothing", vec![], before, both),
        ("at the time of the end", vec![], "10:02:30", neither),
        ("behind the end", vec![], "10:02:31", neither),
        (
            "counted a worker",
            end(count(&["worker"], 0)),
            before,
            (true, false),
        ),
        (
            "counted a command",
            end(count(&["command"], 0)),
            before,
            both,
        ),
        ("did not count", end(Value::Null), before, (true, false)),
        (
            "a turn runs",
            vec![begins(1, 20, "10:05:00")],
            before,
            neither,
        ),
        ("the clock was set back", set_back(), "10:01:10", both),
        ("before the clock was set back", set_back(), before, neither),
    ] {
        let life = life(&rests_and(&more));
        let is_over = |rests| life.outlived(time(began), rests);
        assert_eq!((is_over(true), is_over(false)), expected, "{name}");
    }
    let mut starts = events("10:00:00");
    starts.retain(|event| event["turn"].is_null());
    let no_turn = life(&starts);
    assert!(
        !no_turn.outlived(time("10:00:01"), true),
        "no turn of it ended"
    );
}

/// What a worker did ended with the process that it ran in. Where the clock was set back between the end of that
/// process and the start of the next, a worker of the next has a time from before the end: it is none of the process
/// that is gone.
#[test]
fn a_worker_of_the_next_process_is_not_gone_with_the_one_before() {
    for (next, rows) in [
        (
            "10:03:10",
            [
                ("10:02:40", true),
                ("10:03:00", true),
                ("10:03:01", false),
                ("10:03:20", false),
            ],
        ),
        (
            "10:02:35",
            [
                ("10:02:34", true),
                ("10:02:35", false),
                ("10:02:40", false),
                ("10:03:01", false),
            ],
        ),
    ] {
        let more = [
            closes(30, "10:03:00", "closed"),
            opens(31, next, "session.resumed"),
        ];
        let life = life(&rests_and(&more));
        for (began, is_gone) in rows {
            assert_eq!(life.is_gone(time(began)), is_gone, "{next}: {began}");
        }
    }
}

/// The harness moves a call of a server that takes two minutes to the background, and nobody has seen it say so.
#[test]
fn a_call_that_may_go_on_holds_the_session() {
    let served = "mcp__ledger__add";
    let call = |at: &str| calls(0, 20, at, served);
    let end = |at: &str, outcome: &str| {
        let data = json!({"harness_id": "toolu_20", "tool": served, "outcome": outcome});
        in_turn(0, 21, at, "tool.finished", data)
    };
    let report = |id: u8, duration: Option<u64>| {
        let on = json!({"kind": "finished", "result_size": null, "duration": duration});
        let data = json!({"about": end("10:00:00", "ok")["id"], "on": on});
        in_turn(0, id, "10:02:01", "tool.reported", data)
    };
    let (began, over) = ("10:00:00", "10:02:30");
    for (name, more, runs_on) in [
        ("no end", vec![call(began)], true),
        (
            "109 s by the times",
            vec![call(began), end("10:01:49", "ok")],
            false,
        ),
        (
            "110 s by the times",
            vec![call(began), end("10:01:50", "ok")],
            true,
        ),
        ("no start", vec![end("10:01:49", "ok")], true),
        (
            "an end from before its start",
            vec![call("10:01:00"), end("10:00:30", "ok")],
            true,
        ),
        (
            "closed with the turn",
            vec![call("10:02:29"), end(over, "interrupted")],
            true,
        ),
        (
            "refused with the turn",
            vec![call("10:02:29"), end(over, "refused")],
            true,
        ),
        (
            "refused before, so that it never ran",
            vec![call(began), end("10:02:00", "refused")],
            false,
        ),
        (
            "37 ms, which waited for a yes",
            vec![call(began), end("10:02:00", "ok"), report(30, Some(37))],
            false,
        ),
        (
            "110 s as the harness says",
            vec![
                call("10:01:59"),
                end("10:02:00", "ok"),
                report(30, Some(110_000)),
            ],
            true,
        ),
        (
            "a report without a time",
            vec![call(began), end("10:02:00", "ok"), report(30, None)],
            true,
        ),
        (
            "of two reports the longer",
            vec![
                call(began),
                end("10:02:00", "ok"),
                report(30, Some(110_000)),
                report(31, Some(37)),
            ],
            true,
        ),
        (
            "of two reports the longer, whichever came first",
            vec![
                call(began),
                end("10:02:00", "ok"),
                report(30, Some(37)),
                report(31, Some(110_000)),
            ],
            true,
        ),
    ] {
        let expected = if runs_on { left(served) } else { None };
        assert_eq!(held(&rests_with(&more)), expected, "{name}");
    }
    // A tool that is not known to leave nothing holds it however short its call was, and one that never ran does not.
    let of_unknown = |at: &str, outcome: &str| {
        let mut end = end(at, outcome);
        end["data"]["tool"] = json!("SomethingNew");
        rests_with(&[calls(0, 20, "10:01:59", "SomethingNew"), end])
    };
    assert_eq!(held(&of_unknown("10:02:00", "ok")), left("SomethingNew"));
    assert_eq!(held(&of_unknown(over, "refused")), left("SomethingNew"));
    assert_eq!(held(&of_unknown("10:02:00", "refused")), None);
    for tool in SEEN {
        assert_eq!(
            held(&rests_with(&[calls(0, 20, "10:02:00", tool)])),
            None,
            "{tool}"
        );
    }
    // Nobody can tell which end is that of a call without an id.
    let mut unnamed = end("10:00:30", "ok");
    unnamed["data"]["harness_id"] = Value::Null;
    assert_eq!(held(&rests_with(&[unnamed])), left(served));
    // A worker's call runs in the same process.
    let mut by_a_worker = call(began);
    by_a_worker["agent"] = json!("01b9061f-0000-7000-8000-0000000000aa");
    assert_eq!(held(&rests_with(&[by_a_worker])), left(served));
}

/// An event that this build cannot read may be the start of a turn or of a process, or a call that left something. By
/// hand: another build wrote it.
#[test]
fn an_event_that_nobody_can_read_holds_the_session() {
    let any = || json!({"of": "a later build"});
    for (kind, holds) in [
        ("permission.something_new", true),
        ("session.something_new", true),
        ("session.ended", true),
        ("tool.called", true),
        ("turn.ended", true),
        ("account.limit_observed", false),
        ("model_request.completed", false),
        ("something_new.began", false),
    ] {
        for at in ["10:02:00", "10:05:00"] {
            let events = rests_and(&[in_turn(0, 20, at, kind, any())]);
            let expected = holds.then_some(Held::NotRead);
            assert_eq!(held(&events), expected, "{kind} at {at}");
        }
    }
    for lacks in ["at", "kind"] {
        let mut event = calls(0, 20, "10:02:20", "Bash");
        event[lacks] = json!(7);
        assert_eq!(held(&rests_and(&[event])), Some(Held::NotRead), "{lacks}");
    }
}

/// What holds a session is said in this order: that it works or waits, what is known to run beside that, why its
/// harness does not say that it rests, and what the log leaves open. Policy and the person go by what it is for them:
/// something that runs, or that nobody can say.
#[test]
fn what_is_known_to_run_is_said_before_what_nobody_knows() {
    let free = life(&rests());
    let alarm = life(&rests_and(&[ends(0, 20, "10:02:40", count(&[], 1))]));
    let second = life(&rests_and(&[opens(20, "10:03:00", "session.resumed")]));
    let runs = life(&rests_and(&[begins(1, 20, "10:05:00")]));
    let silent = Life::default();
    let of = |doing: Doing, workers: usize| Inside {
        doing,
        workers: vec![time("10:09:00"); workers],
    };
    let rests = || of(Doing::Idle, 0);
    let says = |beside| Word::Not {
        why: "has one task in its background".to_owned(),
        beside,
    };
    let (something, unknown) = (Beside::Something, Beside::Unknown);
    let said = |beside| Held::Said("has one task in its background".to_owned(), beside);
    let of_alarm = || counted(&[], 1).expect("a count");
    for (inside, life, word, expected, beside) in [
        (
            of(Doing::Working, 1),
            &alarm,
            says(something),
            Held::Works,
            unknown,
        ),
        (
            of(Doing::Waiting, 1),
            &alarm,
            says(something),
            Held::Asks,
            unknown,
        ),
        (
            of(Doing::Idle, 1),
            &alarm,
            says(something),
            Held::Workers(1),
            something,
        ),
        (rests(), &alarm, says(something), said(something), something),
        (rests(), &alarm, says(unknown), of_alarm(), something),
        (rests(), &alarm, Word::Rests, of_alarm(), something),
        (
            rests(),
            &second,
            says(unknown),
            Held::Processes(2),
            something,
        ),
        (rests(), &runs, says(unknown), Held::NoEnd, something),
        (rests(), &silent, says(unknown), said(unknown), unknown),
        (rests(), &free, says(unknown), said(unknown), unknown),
        (rests(), &free, says(something), said(something), something),
        (rests(), &silent, Word::Rests, Held::NotCounted, unknown),
    ] {
        let held = inside.held(life, &word);
        assert_eq!(held, Some(expected.clone()), "{inside:?}, {word:?}");
        assert_eq!(inside.beside(life, &word), beside, "{expected}");
        assert_eq!(inside.may_be_free(), inside.doing == Doing::Idle);
    }
    assert_eq!(rests().held(&free, &Word::Rests), None);
    assert_eq!(rests().beside(&free, &Word::Rests), Beside::Nothing);
}

/// Each reason goes on from the name of a session.
#[test]
fn each_reason_reads_behind_the_name_of_a_session() {
    let tool = || ExternalId::try_from("Workflow".to_owned()).expect("a name");
    for (held, words) in [
        (Held::Works, "is at work"),
        (Held::Asks, "waits for your answer"),
        (Held::Workers(1), "has a worker that is at work"),
        (Held::Workers(2), "has 2 workers that are at work"),
        (
            counted(&[], 1).expect("a count"),
            "has a prompt that waits for its time",
        ),
        (
            counted(&["workflow"], 1).expect("a count"),
            "has work in its background",
        ),
        (
            Held::Said("has a hook".to_owned(), Beside::Something),
            "has a hook",
        ),
        (
            Held::NotRead,
            "has events that this version of Hive cannot read",
        ),
        (
            Held::Processes(2),
            "may be open 2 times, as in a terminal beside the one in which it began",
        ),
        (
            Held::NotCounted,
            "did not say at the end of its last turn whether anything goes on in it",
        ),
        (Held::NoEnd, "began a turn of which the log holds no end"),
        (
            Held::Left(tool()),
            "called Workflow, which may have left something running that this version of Hive cannot see",
        ),
    ] {
        assert_eq!(held.to_string(), words);
    }
}

/// A worker of a process of its own survives the session, and one that another session hosts does not end
/// with this one: neither holds it back. By hand: Hive writes the start of an agent that has a session of its own.
#[test]
fn a_worker_that_runs_elsewhere_does_not_end_with_the_session() {
    let mut events = events("10:02:30");
    let last = events.last().expect("an event").clone();
    let begins = events
        .iter()
        .find(|event| event["kind"] == "session.started")
        .expect("a start")
        .clone();
    let own = json!("01b9061f-0000-7000-8000-0000000000aa");
    let mut start = another(
        &last,
        10,
        "10:02:00",
        "agent.started",
        started(&last["agent"], "own_session"),
    );
    start["agent"] = own.clone();
    start["session"] = Value::Null;
    events.push(start);
    let mut session = another(
        &last,
        11,
        "10:02:01",
        "session.started",
        begins["data"].clone(),
    );
    session["version"] = begins["version"].clone();
    session["data"]["harness_id"] = json!("33333333-3333-4333-8333-333333333333");
    session["agent"] = own.clone();
    session["session"] = json!("01b9061f-0000-7000-8000-0000000000ab");
    events.push(session);
    let mut hosted = another(
        &last,
        12,
        "10:02:02",
        "agent.started",
        started(&own, "in_session"),
    );
    hosted["agent"] = json!("01b9061f-0000-7000-8000-0000000000ac");
    hosted["session"] = Value::Null;
    events.push(hosted);
    let inside = of(&events).expect("the tree holds the session");
    assert_eq!(inside, Inside::NOTHING);
}

/// Every state of a session that is not at rest keeps it from policy: also one that compacts its context, which
/// no event says yet.
#[test]
fn a_session_does_what_its_last_state_says() {
    let since = time("10:00:00");
    let after = |states: &[State]| {
        let states: Vec<StateAt> = states
            .iter()
            .map(|state| StateAt {
                state: *state,
                since,
            })
            .collect();
        super::doing(&states)
    };
    let idle = State::Idle(Idle::Unknown);
    for (states, expected) in [
        (&[][..], None),
        (&[State::Starting], Some(Doing::Working)),
        (&[State::Running], Some(Doing::Working)),
        (&[State::Compacting], Some(Doing::Working)),
        (&[idle, State::Compacting], Some(Doing::Working)),
        (&[State::Waiting], Some(Doing::Waiting)),
        (&[State::Waiting, idle], Some(Doing::Waiting)),
        (&[State::Waiting, idle, idle], Some(Doing::Waiting)),
        (&[State::Waiting, State::Running, idle], Some(Doing::Idle)),
        (&[State::Running, State::Ended], Some(Doing::Idle)),
        (&[State::Running, State::Lost], Some(Doing::Idle)),
    ] {
        assert_eq!(after(states), expected, "{states:?}");
    }
}

#[test]
fn nothing_is_said_of_a_session_that_the_tree_does_not_hold() {
    let mut events = events("10:02:30");
    events.retain(|event| event["kind"] == "session.launched");
    assert_eq!(of(&events), None);
}

/// A session that is starting works, and one that asked something waits until the last of its questions is
/// answered, whatever it did meanwhile. That it is done and waits for a word is no question.
#[test]
fn a_session_that_starts_or_waits_is_not_idle() {
    let all = events("10:02:30");
    let ends = all.last().expect("an event").clone();
    assert_eq!(ends["kind"], "turn.ended");
    let session = ends["session"].clone();
    let mut starts = events("10:00:00");
    starts.retain(|event| event["kind"] != "turn.started");
    assert_eq!(does(&starts), Doing::Working, "before its first prompt");

    let digest = |of: char| format!("sha256:{}", of.to_string().repeat(64));
    let raised = |id: u8, at: &str, item: &str, kind: &str| {
        let mut asked = another(
            &ends,
            id,
            at,
            "needs_you.raised",
            json!({
                "id": item, "kind": {"kind": kind},
                "question": digest('a'), "options": [{"text": digest('b'), "then": digest('c')}],
                "recommended": 0, "deadline": null,
            }),
        );
        asked["source"] = json!("hive");
        asked["session"] = session.clone();
        asked
    };
    let items = [
        "01b8eef3-1bc0-70d5-85e9-7d3ce5fec033",
        "01b8eef3-1bc0-70d5-85e9-7d3ce5fec034",
        "01b8eef3-1bc0-70d5-85e9-7d3ce5fec035",
    ];
    let mut open = all.clone();
    open.retain(|event| event["kind"] != "turn.ended");
    open.push(raised(20, "10:02:10", items[0], "question"));
    open.push(raised(23, "10:02:11", items[1], "question"));
    assert_eq!(does(&open), Doing::Waiting);
    open.push(ends.clone());
    assert_eq!(
        does(&open),
        Doing::Waiting,
        "its turn ended and nobody answered"
    );
    // The next turn begins, which says that it went on, and ends.
    let started = all
        .iter()
        .find(|event| event["kind"] == "turn.started")
        .expect("a turn");
    let mut again = another(
        started,
        21,
        "10:02:40",
        "turn.started",
        json!({"harness_id": null}),
    );
    again["turn"] = json!("01b9061f-0000-7000-8000-0000000000bb");
    open.push(again.clone());
    assert_eq!(does(&open), Doing::Working);
    let mut over = ends.clone();
    over["id"] = json!("01b9061f-0000-7000-8000-000000000022");
    over["at"] = json!("2030-01-09T10:02:50.000Z");
    over["turn"] = again["turn"].clone();
    open.push(over);
    assert_eq!(does(&open), Doing::Waiting, "nobody answered yet");
    let mut answers = |id: u8, at: &str, item: &str| {
        let mut answered = raised(id, at, item, "question");
        answered["kind"] = json!("needs_you.answered");
        answered["actor"] = json!({"kind": "person", "person": PERSON});
        answered["data"] = json!({"item": item, "choice": 0, "text": null});
        open.push(answered);
        does(&open)
    };
    assert_eq!(answers(24, "10:03:00", items[1]), Doing::Waiting);
    assert_eq!(answers(25, "10:03:10", items[0]), Doing::Idle);
    open.push(raised(26, "10:03:20", items[2], "done"));
    assert_eq!(does(&open), Doing::Idle, "it is done and asks nothing");
    // Of the kinds of the inbox those alone hold it whose answer goes back to it.
    for (kind, asks) in [
        (json!({"kind": "plan"}), true),
        (json!({"kind": "question"}), true),
        (
            json!({"kind": "handle", "handle": "vault:ledger-key"}),
            true,
        ),
        (
            json!({"kind": "secret", "secret": {"kind": "handle", "handle": "vault:ledger-key"}}),
            true,
        ),
        (
            json!({"kind": "limit", "used_up": null, "move_to": null, "window": null}),
            false,
        ),
        (json!({"kind": "done"}), false),
    ] {
        let of_kind: NeedsYouKind = serde_json::from_value(kind.clone()).expect("a kind");
        assert_eq!(is_asked(&of_kind), asks, "{kind}");
    }
}
