//! Each row is a stream of invented lines, in the order and the shape in which live sittings of Claude Code 2.1.354
//! showed them, with what it says of the rest of its session after each.

use serde_json::{Value, json};

use super::*;

fn version(text: &str) -> HarnessVersion {
    HarnessVersion::from_reported(text).expect("a version")
}

fn seen() -> HarnessVersion {
    version("2.1.354")
}

fn system(subtype: &str, keys: Value) -> Value {
    let mut line = json!({
        "type": "system", "subtype": subtype, "uuid": "u", "session_id": "s", "written_at": "w",
    });
    for (key, value) in keys.as_object().expect("keys") {
        line[key] = value.clone();
    }
    line
}

fn state(state: &str) -> Value {
    system("session_state_changed", json!({"state": state}))
}

/// The whole set of what runs in the background, by the types of its tasks.
fn background(types: &[&str]) -> Value {
    let task = |(nth, kind)| json!({"task_id": format!("t{nth}"), "task_type": kind, "description": "Waits."});
    let tasks: Vec<Value> = types.iter().enumerate().map(task).collect();
    system("background_tasks_changed", json!({"tasks": tasks}))
}

fn hook(subtype: &str, id: &str, point: &str) -> Value {
    system(
        subtype,
        json!({"hook_id": id, "hook_event": point, "hook_name": point}),
    )
}

/// A watch, which the harness calls no work of the session.
fn with_a_watch(mut set: Value) -> Value {
    let tasks = set["tasks"].as_array_mut().expect("tasks");
    tasks.push(json!({"task_id": "w", "task_type": "monitor", "ambient": true}));
    set
}

fn begins(id: &str) -> Value {
    hook("hook_started", id, "Stop")
}

fn ends(id: &str) -> Value {
    ends_with(id, "success")
}

/// As in a line that says no code, which was never seen.
fn ends_with(id: &str, outcome: &str) -> Value {
    let mut line = hook("hook_response", id, "Stop");
    line["outcome"] = json!(outcome);
    line
}

fn ends_by(id: &str, outcome: &str, code: i64) -> Value {
    let mut line = ends_with(id, outcome);
    line["exit_code"] = json!(code);
    line
}

/// No line of the stream: the clock of Hive moves on by this, or back.
fn passes(millis: i64) -> Value {
    json!({ "passes": millis })
}

/// The while is over in which an end may wake the agent.
fn long_after() -> Value {
    passes(i64::try_from(WAKES_WITHIN).expect("a number"))
}

fn says(text: &str) -> Value {
    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}})
}

fn result() -> Value {
    json!({"type": "result", "subtype": "success", "num_turns": 1})
}

/// The first turn of a session, up to the hook at its end.
fn turn() -> Vec<Value> {
    let point = "UserPromptSubmit";
    let mut response = hook("hook_response", "h0", point);
    (response["outcome"], response["exit_code"]) = (json!("success"), json!(0));
    vec![
        state("running"),
        system("init", json!({"claude_code_version": "2.1.354"})),
        hook("hook_started", "h0", point),
        response,
        says("FIRST"),
    ]
}

fn time(millis: i64) -> Option<Timestamp> {
    Some(Timestamp::from_unix_millis(1_790_000_000_000 + millis).expect("a time"))
}

/// A reading of these lines, and the milliseconds that passed by its end.
fn read_to(lines: &[Value]) -> (Rest, i64) {
    let (mut rest, mut passed) = (Rest::default(), 0);
    for line in lines {
        match line["passes"].as_i64() {
            Some(millis) => passed += millis,
            None => rest.take(line.to_string().as_bytes(), || time(passed)),
        }
    }
    (rest, passed)
}

/// A reading of these lines.
fn of(lines: &[Value]) -> Rest {
    read_to(lines).0
}

/// What `rest` says at the start of the clock.
fn says_now(rest: &mut Rest) -> Option<Busy> {
    rest.busy(Some(&seen()), time(0))
}

fn busy(lines: &[Value]) -> Option<Busy> {
    let (mut rest, passed) = read_to(lines);
    rest.busy(Some(&seen()), time(passed))
}

/// Each line of a stream with what the session is once it came. A line of a turn that is passed over changes nothing.
#[track_caller]
fn follow(steps: Vec<(Value, Option<Busy>)>) {
    let mut lines = turn();
    assert_eq!(busy(&lines), Some(Busy::Works));
    for (nth, (line, expected)) in steps.into_iter().enumerate() {
        lines.push(line);
        assert_eq!(
            busy(&lines),
            expected,
            "after the step {nth}: {}",
            lines[lines.len() - 1]
        );
    }
}

/// A hook at `Stop` refuses the end after a while, and a second one lets it pass. The session rests at the `idle`
/// alone, which comes once neither runs.
#[test]
fn a_session_does_not_rest_while_a_hook_at_the_end_of_its_turn_runs() {
    let works = || Some(Busy::Works);
    follow(vec![
        (begins("h1"), works()),
        (ends("h1"), works()),
        (says("SECOND"), works()),
        (begins("h2"), works()),
        (ends("h2"), works()),
        (result(), works()),
        (state("idle"), None),
    ]);
}

/// The session is `idle` while a command of it runs in the background, and the end of that command wakes it.
#[test]
fn a_session_does_not_rest_while_a_task_runs_in_its_background() {
    let works = || Some(Busy::Works);
    let one = || Some(Busy::Background(1));
    follow(vec![
        (background(&["local_bash"]), works()),
        (background(&["local_bash", "local_agent"]), works()),
        (begins("h1"), works()),
        (ends("h1"), works()),
        (result(), works()),
        (background(&["local_bash"]), works()),
        (result(), works()),
        (state("idle"), one()),
        // Whatever the harness says of one task, the set is what counts.
        (
            system(
                "task_notification",
                json!({"task_id": "t0", "status": "completed"}),
            ),
            one(),
        ),
        (
            background(&["local_bash", "local_bash"]),
            Some(Busy::Background(2)),
        ),
        // The harness says a moment later that it works, as the end of the last one wakes the agent.
        (background(&["local_bash"]), one()),
        (background(&[]), Some(Busy::Woken)),
        // The same word once more is no word on what ended since.
        (state("idle"), Some(Busy::Woken)),
        (passes(4), Some(Busy::Woken)),
        (state("running"), works()),
        (result(), works()),
        (long_after(), works()),
        (state("idle"), None),
        // The set names one of which the harness tells the agent nothing. Nothing says so, and nothing follows.
        (background(&["local_bash"]), one()),
        (long_after(), one()),
        (background(&[]), Some(Busy::Woken)),
        (passes(9_999), Some(Busy::Woken)),
        (passes(1), None),
    ]);
}

/// The harness may write a state more than once, and the `idle` of a turn before its `result`. The last state counts,
/// whatever stands beside it, and no line is taken for a change.
#[test]
fn a_session_rests_by_the_last_state_wherever_it_stands() {
    let works = || Some(Busy::Works);
    follow(vec![
        (state("running"), works()),
        (state("idle"), None),
        (result(), None),
        (state("idle"), None),
        (state("running"), works()),
        (state("running"), works()),
        (state("idle"), None),
        (state("idle"), None),
        (result(), None),
        // Its turn ends beside a worker, and no `idle` comes.
        (state("running"), works()),
        (background(&["local_agent"]), works()),
        (result(), works()),
        (background(&[]), works()),
        (result(), works()),
        (long_after(), works()),
        (state("idle"), None),
    ]);
}

/// A hook that may wake the agent runs on behind the `idle`.
#[test]
fn a_session_does_not_rest_while_a_hook_runs_that_its_turn_did_not_wait_for() {
    let works = || Some(Busy::Works);
    let hook = || Some(Busy::Hook("Stop".to_owned()));
    follow(vec![
        (begins("h1"), works()),
        (begins("h2"), works()),
        (result(), works()),
        (state("idle"), hook()),
        (ends("h2"), hook()),
        // One that nobody saw begin.
        (ends("h3"), hook()),
        (ends("h1"), None),
        // One with the code 2 may wake the agent, and the harness says 4 ms later that it works.
        (begins("h4"), hook()),
        (ends_by("h4", "error", 2), Some(Busy::Woken)),
        (passes(4), Some(Busy::Woken)),
        (state("running"), works()),
        (result(), works()),
        (long_after(), works()),
        (state("idle"), None),
    ]);
}

/// A task that the harness calls `ambient`, as a watch, holds the session while it runs, since it ends with the process,
/// and its end wakes nobody. What ends beside it does.
#[test]
fn a_watch_holds_the_session_and_its_end_does_not() {
    let (none, work) = (|| background(&[]), || background(&["local_bash"]));
    let (one, two) = (Some(Busy::Background(1)), Some(Busy::Background(2)));
    for (what, line, expected, after) in [
        ("it runs on", with_a_watch(none()), &one, &one),
        ("the work begins", with_a_watch(work()), &two, &two),
        ("it is over", none(), &None, &None),
    ] {
        let lines = [turn(), vec![state("idle"), with_a_watch(none()), line]].concat();
        assert_eq!(busy(&lines), *expected, "{what}");
        let after_it = [&lines[..], &[long_after()]].concat();
        assert_eq!(busy(&after_it), *after, "{what}");
    }
    let woken = Some(Busy::Woken);
    follow(vec![
        (with_a_watch(work()), Some(Busy::Works)),
        (state("idle"), two),
        // The work is over, and the watch is what holds the session.
        (with_a_watch(none()), one),
        (none(), woken),
        (long_after(), None),
    ]);
}

/// How a hook ended that its turn did not wait for. The rows with a code are the six of a live sitting. The one that is
/// to wake the agent and the one that is not end with the same line, so each holds the session for the same while.
#[test]
fn a_session_rests_once_a_hook_is_over_that_wakes_nobody() {
    for (what, line, may_wake) in [
        ("it failed", ends_by("h1", "error", 1), false),
        ("its time was up", ends_by("h1", "error", 143), false),
        ("it ended well", ends_by("h1", "success", 0), false),
        ("the code that wakes", ends_by("h1", "error", 2), true),
        ("the code counts alone", ends_by("h1", "success", 2), true),
        ("no code, and well", ends_with("h1", "success"), false),
        ("no code", ends_with("h1", "error"), true),
        (
            "no code, a new word",
            ends_with("h1", "something new"),
            true,
        ),
        ("neither", hook("hook_response", "h1", "Stop"), true),
    ] {
        let lines = [turn(), vec![begins("h1"), result(), state("idle"), line]].concat();
        let after = |more: &[Value]| busy(&[&lines[..], more].concat());
        let woken = may_wake.then_some(Busy::Woken);
        assert_eq!(after(&[]), woken, "{what}");
        assert_eq!(after(&[passes(9_999)]), woken, "{what}");
        assert_eq!(after(&[long_after()]), None, "{what}");
    }
}

/// What may wake the agent ends in the turn or between its `result` and the `idle`, and the harness says behind the
/// `idle` that the session works. So each such end holds the session for the while, wherever it stands.
#[test]
fn an_end_just_before_the_rest_holds_the_session() {
    let hook = || vec![begins("h1"), ends_by("h1", "error", 2)];
    let task = || vec![background(&["local_bash"]), background(&[])];
    for (what, before, between) in [
        ("a hook in the turn", hook(), vec![]),
        ("a hook behind the result", vec![], hook()),
        ("a task in the turn", task(), vec![]),
        ("a task behind the result", vec![], task()),
        // That it works again is the end of the question and no word on the task.
        (
            "a task, and the person answered since",
            [task(), vec![state("requires_action"), state("running")]].concat(),
            vec![],
        ),
    ] {
        let mut lines = [turn(), before, vec![result()], between].concat();
        assert_eq!(busy(&lines), Some(Busy::Works), "{what}");
        lines.extend([passes(3), state("idle")]);
        assert_eq!(busy(&lines), Some(Busy::Woken), "{what}");
        let woken = [&lines[..], &[passes(1), state("running")]].concat();
        assert_eq!(busy(&woken), Some(Busy::Works), "{what}");
        lines.push(long_after());
        assert_eq!(busy(&lines), None, "{what}");
    }
}

/// The while goes by the clock of Hive. Where that was set back it begins anew, and where there is none nobody knows
/// that it is over.
#[test]
fn the_while_after_an_end_is_counted_by_the_clock_that_hive_has() {
    let woken = Some(Busy::Woken);
    let ended = [
        turn(),
        vec![state("idle"), begins("h1"), ends_by("h1", "error", 2)],
    ]
    .concat();
    let says = |rest: &mut Rest, now| rest.busy(Some(&seen()), now);
    let mut rest = of(&ended);
    assert_eq!(says(&mut rest, time(9_999)), woken);
    assert_eq!(says(&mut rest, time(-60_000)), woken, "set back");
    assert_eq!(says(&mut rest, time(-50_001)), woken);
    assert_eq!(says(&mut rest, time(-50_000)), None);
    assert_eq!(says(&mut of(&ended), None), woken, "none to ask");
    let mut rest = Rest::default();
    for line in &ended {
        rest.take(line.to_string().as_bytes(), || None);
    }
    assert_eq!(says(&mut rest, time(60_000)), woken, "none as it was read");
    let mut rest = of(&[turn(), vec![state("idle")]].concat());
    assert_eq!(says(&mut rest, None), None, "nothing ended");
}

/// Each state but `idle` is none of rest, also one that this build does not know.
#[test]
fn a_session_rests_in_no_state_but_idle() {
    for (word, expected) in [
        ("idle", None),
        ("running", Some(Busy::Works)),
        ("requires_action", Some(Busy::Asks)),
        ("something new", Some(Busy::Works)),
    ] {
        let lines = [turn(), vec![state("idle"), state(word)]].concat();
        assert_eq!(busy(&lines), expected, "{word}");
    }
    // A prompt that the harness takes up, before it says that it runs.
    let taken = |state: &str| json!({"type": "command_lifecycle", "state": state, "command_uuid": "3f0c1f0e-5a53-4cf3-9d5a-000000000001"});
    for (word, expected) in [
        ("started", Some(Busy::Works)),
        ("completed", None),
        ("something new", None),
    ] {
        let lines = [turn(), vec![state("idle"), taken(word)]].concat();
        assert_eq!(busy(&lines), expected, "{word}");
    }
}

/// How far the harness is with a prompt, as its lines say it where a stream is read again and nobody notes what was
/// given. One that waits in it holds the session, and one that it is done with does not, also where it never took it up.
#[test]
fn a_prompt_holds_the_session_by_what_the_harness_says_of_it() {
    let prompt = |state: &str| json!({"type": "command_lifecycle", "state": state, "command_uuid": "3f0c1f0e-5a53-4cf3-9d5a-000000000001"});
    let prompted = || Some(Busy::Prompted);
    let works = || Some(Busy::Works);
    follow(vec![
        (prompt("queued"), works()),
        (result(), works()),
        (state("idle"), prompted()),
        (long_after(), prompted()),
        (prompt("started"), works()),
        (state("running"), works()),
        // It is told of once more, and was taken up.
        (prompt("queued"), works()),
        (result(), works()),
        (state("idle"), None),
        (prompt("completed"), None),
    ]);
    for word in ["completed", "cancelled", "discarded"] {
        follow(vec![
            (prompt("queued"), works()),
            (state("idle"), prompted()),
            (prompt("something new"), prompted()),
            (prompt(word), None),
            // It is given again.
            (prompt("queued"), prompted()),
        ]);
    }
}

/// A prompt that Hive gave the session holds it from then on, until the harness says that it takes it up: by then the
/// session works. One that is given again after the harness took it up is not on its way, and neither is one that
/// did not reach it.
#[test]
fn a_prompt_on_its_way_holds_the_session() {
    let prompt = |nth: u32| {
        let text = format!("3f0c1f0e-5a53-4cf3-9d5a-{nth:012}");
        (
            json!({"type": "command_lifecycle", "state": "started", "command_uuid": text}),
            text,
        )
    };
    let id = |text: &str| ExternalId::from_reported(text).expect("an id");
    let says = says_now;
    let take = |rest: &mut Rest, line: &Value| rest.take(line.to_string().as_bytes(), || time(0));
    let mut rest = Rest::default();
    let ((begins, first), (_, second)) = (prompt(1), prompt(2));
    rest.gives(Some(&id(&first)));
    assert_eq!(
        says(&mut rest),
        Some(Busy::Prompted),
        "before the harness said anything"
    );
    let idle = state("idle");
    for line in turn() {
        take(&mut rest, &line);
    }
    assert_eq!(says(&mut rest), Some(Busy::Works));
    take(&mut rest, &idle);
    assert_eq!(
        says(&mut rest),
        Some(Busy::Prompted),
        "it waited while the turn before it ran"
    );
    take(&mut rest, &begins);
    assert_eq!(says(&mut rest), Some(Busy::Works), "no state says so yet");
    take(&mut rest, &idle);
    assert_eq!(says(&mut rest), None);
    rest.gives(Some(&id(&first)));
    assert_eq!(says(&mut rest), None, "it was taken up before");
    rest.gives(Some(&id(&second)));
    assert_eq!(says(&mut rest), Some(Busy::Prompted));
    rest.gave_not(&id(&second));
    assert_eq!(says(&mut rest), None);
    // No line names a prompt without an id.
    rest.gives(None);
    assert_eq!(says(&mut rest), Some(Busy::Works));
}

/// What a stream does not say is no word of rest: the state, the hooks, or the version that was seen to say it.
#[test]
fn a_stream_that_does_not_say_all_three_is_no_word_of_rest() {
    assert_eq!(busy(&[]), Some(Busy::Silent));
    assert_eq!(busy(&[says("FIRST"), result()]), Some(Busy::Silent));
    let hooks = [begins("h1"), ends("h1")];
    assert_eq!(busy(&hooks), Some(Busy::Silent), "no state");
    // The harness tells of the hooks at the start of a session also where nobody asked for that.
    let untold = ["SessionStart", "Setup"].map(|point| {
        let mut response = hook("hook_response", "h0", point);
        response["outcome"] = json!("success");
        let untold = [hook("hook_started", "h0", point), response, state("idle")];
        assert_eq!(busy(&untold), Some(Busy::Silent), "{point}");
        untold
    });
    let told = [&untold.concat()[..], &hooks].concat();
    assert_eq!(busy(&told), None);
    let mut rest = of(&told);
    for other in ["2.1.347", "2.1.355"] {
        let other = version(other);
        assert_eq!(
            rest.busy(Some(&other), time(0)),
            Some(Busy::Version(Some(other.clone())))
        );
    }
    assert_eq!(rest.busy(None, time(0)), Some(Busy::Version(None)));
}

/// A line that may have said one of the three and that nobody can read holds the session from then on.
#[test]
fn a_line_that_nobody_can_read_holds_the_session() {
    let rests = || [turn(), vec![state("idle")]].concat();
    assert_eq!(busy(&rests()), None);
    for line in [
        json!({"type": WITHHELD, "length": 90_000}),
        json!({"type": "system"}),
        system("session_state_changed", json!({})),
        system("session_state_changed", json!({"state": 1})),
        system("background_tasks_changed", json!({"tasks": "none"})),
        system("hook_started", json!({"hook_event": "Stop"})),
        system("hook_started", json!({"hook_id": "h1"})),
        system("hook_response", json!({})),
    ] {
        let mut lines = rests();
        lines.push(line.clone());
        assert_eq!(busy(&lines), Some(Busy::Unread), "{line}");
        lines.push(state("idle"));
        assert_eq!(busy(&lines), Some(Busy::Unread), "{line}");
    }
    let mut rest = of(&rests());
    rest.take(b"  ", || time(0));
    assert_eq!(says_now(&mut rest), None);
    rest.take(b"{\"type\":", || time(0));
    assert_eq!(says_now(&mut rest), Some(Busy::Unread));
    // Half of a character in the name of a task hides nothing of the set.
    let mut rest = of(&rests());
    let cut = br#"{"type":"system","subtype":"background_tasks_changed","tasks":[{"description":"\ud83d"}]}"#;
    rest.take(cut, || time(0));
    assert_eq!(says_now(&mut rest), Some(Busy::Background(1)));
}

/// Of a line that tells of a hook only what says that it runs is kept, also where a text in it was cut inside a
/// character. Every other line is kept as it came, byte for byte.
#[test]
fn a_line_on_a_hook_is_kept_without_what_the_hook_wrote() {
    let kept = |line: &str| {
        String::from_utf8(without_output(line.as_bytes()).into_owned()).expect("a text")
    };
    let cut = r#"{"type":"system", "subtype":"hook_response","hook_id":"h1","hook_name":"Stop:x","stdout":"\ud83d","exit_code":2,"outcome":"error"}"#;
    assert_eq!(
        kept(cut),
        r#"{"type":"system","subtype":"hook_response","hook_id":"h1","outcome":"error","exit_code":2}"#
    );
    // What is left reads as the whole line does, and a line without its id stays one that nobody can read.
    let mut unnamed = begins("h1");
    unnamed["hook_id"] = Value::Null;
    let (well, wakes) = (ends("h1"), ends_by("h1", "error", 2));
    for line in [begins("h1"), well, wakes, ends_with("h1", "error"), unnamed] {
        let read = |line: &str| {
            let mut rest = of(&[begins("h1")]);
            rest.take(line.as_bytes(), || time(0));
            rest
        };
        let line = line.to_string();
        assert_eq!(read(&kept(&line)), read(&line), "{line}");
    }
    for other in [
        r#"{"type":"system",  "subtype":"init","tools":["hook_started"]}"#,
        r#"{"type":"user","subtype":"hook_response","stdout":"a"}"#,
        r#"{"type":"system"}"#,
        "no JSON",
        "",
    ] {
        assert_eq!(kept(other), other);
    }
}

/// Each reason goes on from the name of a session.
#[test]
fn each_reason_reads_behind_the_name_of_a_session() {
    for (busy, words) in [
        (
            Busy::Unheld,
            "runs in no process of which Hive reads the output",
        ),
        (
            Busy::Behind,
            "was taken up again, and its output is not read to the end yet",
        ),
        (
            Busy::Version(Some(version("2.1.347"))),
            "runs Claude Code 2.1.347, which this version of Hive has not seen to say whether anything goes on in it",
        ),
        (
            Busy::Version(None),
            "has not said yet which version of Claude Code it runs",
        ),
        (Busy::Unread, "wrote something that Hive could not read"),
        (
            Busy::Silent,
            "does not say whether it works, as one that an earlier version of Hive started",
        ),
        (
            Busy::Prompted,
            "was given a prompt that it has not taken up yet",
        ),
        (Busy::Works, "is at work"),
        (Busy::Asks, "waits for your answer"),
        (
            Busy::Hook("Stop".to_owned()),
            "has a hook at Stop that still runs",
        ),
        (Busy::Background(1), "has one task in its background"),
        (Busy::Background(2), "has 2 tasks in its background"),
        (
            Busy::Woken,
            "may go on with something that ended in its background",
        ),
    ] {
        assert_eq!(busy.to_string(), words);
    }
}
