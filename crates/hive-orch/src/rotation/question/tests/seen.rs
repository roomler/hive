//! What the harness 2.1.354 was seen to do with a prompt of Hive, as it happened and as the log gets it: a hook of it runs
//! beside it and tells of a thing some milliseconds later, and a line of the transcript later still. Each case goes
//! through the real adapter.

use std::collections::BTreeSet;

use hive_adapter::Whose;
use hive_claude::conversation::read;
use hive_core::cost::{Billing, TokenCountFields, TokenCounts};
use hive_core::event::model_request;
use hive_core::event::session::CarryHow;
use hive_core::placement::DialSetting;

use super::*;
use crate::handoff::ask;
use crate::handoff::format::Sections;
use crate::pack::gather::{Gather, Givers};
use crate::pack::tools;
use crate::rotation::await_handoff::{For, Heard, settle};
use crate::rotation::listen::Still;

const SESSION: &str = "9b1e9c2d-7a40-4f3e-9d61-0c8a2f4b7e15";

/// The number of the prompt that is the question. Another one is a prompt of the person.
const QUESTION: u32 = 2;

/// What happens in a session.
#[derive(Clone, Copy, Debug)]
enum What {
    /// Hive writes that it sends the prompt of this number.
    Sent(u32),
    /// The stream says that the harness takes the prompt of this number up.
    Up(u32),
    /// A hook at this point, in the turn of this number.
    Hook(&'static str, u32),
    /// A hook at this point of a worker that the turn of this number began.
    Worker(&'static str, u32),
    /// The line of a request in the transcript.
    Request,
    /// A request that telemetry tells of, as that for the title of the session.
    Title,
}
use What::{Hook, Request, Sent, Title, Up, Worker};

/// When it happens, how much later the log has it, and what, in milliseconds.
type Item = (u64, u64, What);

fn prompt(nth: u32) -> ExternalId {
    let text = format!("5ede7d82-cbd1-4e6b-9fc9-{nth:012}");
    ExternalId::from_reported(&text).expect("the id that Hive gave its prompt")
}

fn hook(point: &str, turn: u32, is_of_a_worker: bool) -> Value {
    let mut input = json!({
        "hook_event_name": point, "session_id": SESSION, "cwd": "/work/orchard",
        "prompt_id": format!("a7c2f1de-0b34-4c55-8d16-{turn:012}"), "permission_mode": "default",
        "tool_name": "Bash", "tool_use_id": format!("toolu_{turn}{is_of_a_worker}"),
        "tool_input": {"command": "sleep 15"},
        "tool_response": {"stdout": "", "stderr": "", "interrupted": false}, "prompt": "orchard",
        "stop_hook_active": false, "source": "user", "reason": "stop", "trigger": "auto",
        "error": "rate_limit", "background_tasks": [], "session_crons": [],
    });
    if is_of_a_worker {
        input["agent_id"] = json!("worker-1");
        input["agent_type"] = json!("general-purpose");
    }
    input
}

/// The time `ms` milliseconds into the session.
fn after(start: Timestamp, ms: u64) -> Timestamp {
    let a_while = Duration::from_millis(ms).expect("a while");
    start.checked_add(a_while).expect("a time")
}

/// What the adapter and Hive write of it.
fn written(log: &Log, what: What) -> Vec<Event> {
    let cx = Cx::new(log.node, &log.clock, &log.entropy, &log.known);
    let observe = |input: &Value| {
        let bytes = serde_json::to_vec(input).expect("the input writes");
        hooks::observe(&declaration(), &bytes, &cx).events
    };
    let request = |source: Source| {
        let data = model_request::Completed {
            harness_id: None,
            model: DialSetting::from_reported("model-a").expect("a model"),
            tokens: TokenCounts::new(TokenCountFields::default()).expect("no tokens"),
            billing: Billing::NONE,
        };
        let mut fields = log.hive(data.into()).into_fields();
        fields.source = source;
        vec![Event::new(fields).expect("an event")]
    };
    match what {
        Sent(nth) => {
            let body = if nth == QUESTION {
                questions().remove(0)
            } else {
                reference("Go on.")
            };
            vec![log.hive(Prompted::new(Some(prompt(nth)), body).into())]
        }
        Up(nth) => log.taken_up(&json!(SESSION), &prompt(nth)),
        Hook(point, turn) => observe(&hook(point, turn, false)),
        Worker(point, turn) => observe(&hook(point, turn, true)),
        Request => request(Source::TranscriptImport),
        Title => request(Source::Telemetry),
    }
}

/// Plays a session: the log gets each event in the order of its coming, one for each id as the store keeps it. Whoever
/// waits writes the handoff down once the answer stood for three seconds with nothing new in the log. Gives what the log
/// says of the question, each time that it changes, with the milliseconds.
fn play(items: &[Item]) -> (Vec<String>, SoFar) {
    /// How long an answer stands until it is written down.
    const STANDS: u64 = 3_000;
    let mut log = Log::new(&prompt(QUESTION));
    let start = log.clock.now();
    let mut all = Vec::new();
    for (at, later, what) in items {
        log.clock.set(after(start, *at));
        let events = written(&log, *what);
        all.extend(events.into_iter().map(|event| (at + later, event)));
    }
    all.sort_by_key(|(comes, _)| *comes);
    // These tests draw no id of their own apart.
    let is_hives = |event: &Event| {
        event.source == Source::Hive || matches!(event.data, Data::ModelRequestCompleted(_))
    };
    let mut ids = BTreeSet::new();
    all.retain(|(_, event)| is_hives(event) || ids.insert(event.id));
    let (mut said, mut last) = (Vec::new(), String::from("NotAsked"));
    let mut says = |comes: u64, word: String| {
        if word != last {
            said.push(format!("{comes} {word}"));
            last = word;
        }
    };
    let mut is_kept = false;
    for (nth, (comes, event)) in all.iter().enumerate() {
        log.takes(core::slice::from_ref(event));
        if is_kept {
            says(*comes, format!("{:?}", log.documents.kept().0));
            continue;
        }
        let so_far = log.listening.so_far();
        let SoFar::Answered(answer) = so_far else {
            says(*comes, format!("{so_far:?}"));
            continue;
        };
        let end = answer.at().unix_millis() - start.unix_millis();
        says(*comes, format!("Answered({end})"));
        let next = all.get(nth + 1).map(|(comes, _)| *comes);
        if next.is_none_or(|next| next > comes + STANDS) {
            log.clock.set(after(start, comes + STANDS));
            let (body, complete) = (reference("## Goal"), true);
            log.documents
                .take(&log.hive(HandedOff { body, complete }.into()));
            is_kept = true;
            says(comes + STANDS, format!("{:?}", log.documents.kept().0));
        }
    }
    (said, log.listening.so_far())
}

/// A whole turn without a call, as the harness has it at rest.
fn plain(from: u64, turn: u32) -> Vec<Item> {
    vec![
        (from + 110, 40, Hook("UserPromptSubmit", turn)),
        (from + 820, 1_500, Request),
        (from + 980, 30, Hook("Stop", turn)),
    ]
}

/// A turn of before the question, until it calls a tool.
fn works() -> Vec<Item> {
    vec![
        (0, 0, Sent(1)),
        (5, 2, Up(1)),
        (120, 40, Hook("UserPromptSubmit", 1)),
        (2_500, 1_000, Request),
        (2_800, 60, Hook("PreToolUse", 1)),
    ]
}

/// The same turn with its end.
fn rests() -> Vec<Item> {
    let ends = [
        (4_000, 60, Hook("PostToolUse", 1)),
        (5_000, 900, Request),
        (5_140, 30, Hook("Stop", 1)),
    ];
    [works(), ends.to_vec()].concat()
}

/// The question at rest, and its answer.
fn answers() -> Vec<Item> {
    let asked = vec![(20_000, 0, Sent(2)), (20_005, 1, Up(2))];
    [rests(), asked, plain(20_005, 2)].concat()
}

/// The question comes while a call runs, and the turn takes it in as that call is over. The stream says so after this while.
fn takes_in(sign: (u64, u64)) -> Vec<Item> {
    let joins = [
        (3_500, 0, Sent(2)),
        (4_000, 60, Hook("PostToolUse", 1)),
        (4_170, 40, Hook("UserPromptSubmit", 1)),
        (sign.0, sign.1, Up(2)),
        (5_000, 900, Request),
        (5_160, 30, Hook("Stop", 1)),
    ];
    [works(), joins.to_vec()].concat()
}

/// Plays each, and holds what the log says of it against what is said here.
fn shows(cases: Vec<(&str, Vec<Item>, &[&str])>) {
    for (name, items, expected) in cases {
        assert_eq!(play(&items).0, expected, "{name}");
    }
}

#[test]
fn a_question_at_rest_is_answered_by_the_turn_that_it_begins() {
    let answered = "21015 Answered(20985)";
    let titled = [answers(), vec![(21_500, 5_000, Title)]].concat();
    let mut late = rests();
    late[2].1 = 29_880;
    late[5].1 = 26_100;
    late.extend([
        (20_000, 0, Sent(2)),
        (20_005, 1, Up(2)),
        (20_115, 9_000, Hook("UserPromptSubmit", 2)),
        (20_825, 1_500, Request),
        (20_985, 30, Hook("Stop", 2)),
    ]);
    let behind = |more: Vec<Item>| [answers(), more].concat();
    let goes_on = vec![
        (22_000, 900, Request),
        (22_100, 60, Hook("PreToolUse", 2)),
        (22_500, 60, Hook("PostToolUse", 2)),
        (23_500, 900, Request),
        (23_700, 30, Hook("Stop", 2)),
    ];
    let a_worker = [
        vec![
            (22_000, 60, Worker("PreToolUse", 1)),
            (22_500, 60, Worker("PostToolUse", 1)),
        ],
        plain(30_000, 8),
    ]
    .concat();
    let stopped = [
        rests(),
        vec![
            (20_000, 0, Sent(2)),
            (20_005, 1, Up(2)),
            (20_115, 40, Hook("UserPromptSubmit", 2)),
            (20_600, 30, Hook("Interrupt", 2)),
        ],
    ];
    shows(vec![
        (
            "a title comes later",
            titled,
            &["20000 Waits", answered, "25325 Current"],
        ),
        (
            "hooks come late",
            late,
            &["20000 Waits", answered, "25325 Current"],
        ),
        (
            "a turn that nobody prompted comes behind it",
            behind(plain(40_000, 8)),
            &["20000 Waits", answered, "25325 Current", "40150 Behind"],
        ),
        (
            "a hook at its end sends the agent on",
            behind(goes_on),
            &[
                "20000 Waits",
                answered,
                "22160 Waits",
                "23730 Answered(23700)",
                "27400 Current",
            ],
        ),
        (
            "a worker in the background works on",
            behind(a_worker),
            &["20000 Waits", answered, "25560 Behind"],
        ),
        (
            "somebody stops it",
            stopped.concat(),
            &["20000 Waits", "20630 CutOff"],
        ),
    ]);
}

#[test]
fn a_question_within_a_turn_is_answered_by_the_turn_that_takes_it_in() {
    let whole: &[&str] = &["3500 Waits", "5190 Answered(5160)", "8900 Current"];
    let mut compacts = takes_in((4_220, 2));
    compacts.push((4_100, 60, Hook("PostCompact", 1)));
    // It came behind the last call, so it waits for the end of that turn.
    let waits = [
        rests(),
        vec![(4_500, 0, Sent(2)), (5_190, 1, Up(2))],
        plain(5_190, 2),
    ];
    let between = [takes_in((4_220, 2)), vec![(3_600, 0, Sent(3))]].concat();
    let stops = [
        works(),
        vec![
            (3_500, 0, Sent(2)),
            (3_800, 30, Hook("Interrupt", 1)),
            (3_850, 1, Up(2)),
        ],
        plain(3_850, 2),
    ];
    // The stop of the turn of before comes behind the sign, and the hook of the new one behind both.
    let crossed = [
        works(),
        vec![
            (3_500, 0, Sent(2)),
            (3_805, 1, Up(2)),
            (3_900, 200, Hook("UserPromptSubmit", 2)),
            (3_950, 30, Hook("Interrupt", 1)),
            (4_600, 900, Request),
            (4_800, 30, Hook("Stop", 2)),
        ],
    ];
    shows(vec![
        ("the turn that runs", takes_in((4_220, 2)), whole),
        ("a compaction while it waits", compacts, whole),
        (
            "it waits for the end of the turn that runs",
            waits.concat(),
            &["4500 Waits", "6200 Answered(6170)", "10510 Current"],
        ),
        (
            "the person prompts the agent before that",
            between,
            &["3500 Waits", "3600 Prompted"],
        ),
        (
            "somebody stops that turn",
            stops.concat(),
            &["3500 Waits", "4860 Answered(4830)", "9170 Current"],
        ),
        (
            "the log has that stop later",
            crossed.concat(),
            &[
                "3500 Waits",
                "3980 CutOff",
                "4100 Waits",
                "4830 Answered(4800)",
                "8500 Current",
            ],
        ),
    ]);
}

/// The log has no hook yet of the turn that runs as Hive asks, or the line that says that the question was taken up is read
/// late. Where nobody can say which turn answered, whoever waits gives the question up.
#[test]
fn a_question_is_not_answered_where_the_log_cannot_say_by_which_turn() {
    let quick = [
        vec![
            (0, 0, Sent(1)),
            (5, 2, Up(1)),
            (110, 60, Hook("UserPromptSubmit", 1)),
            (150, 0, Sent(2)),
            (820, 900, Request),
            (980, 30, Hook("Stop", 1)),
            (1_030, 1, Up(2)),
        ],
        plain(1_030, 2),
    ];
    let notice = |begins: u64, later: u64| {
        [
            rests(),
            vec![
                (begins, later, Hook("UserPromptSubmit", 7)),
                (20_000, 0, Sent(2)),
                (20_800, 900, Request),
                (20_950, 30, Hook("Stop", 7)),
                (21_000, 1, Up(2)),
            ],
            plain(21_000, 2),
        ]
        .concat()
    };
    let late = [
        rests(),
        vec![(20_000, 0, Sent(2)), (50_000, 0, Up(2))],
        plain(20_005, 2),
    ]
    .concat();
    let later = |items: Vec<Item>| [items, plain(60_000, 8)].concat();
    let waits: &[&str] = &["20000 Waits"];
    shows(vec![
        (
            "a prompt of the person began the turn that runs",
            quick.concat(),
            &["150 Waits", "2040 Answered(2010)", "6350 Current"],
        ),
        (
            "a notice begins a turn behind the question",
            notice(20_060, 40),
            waits,
        ),
        (
            "a notice began it right before the question",
            notice(19_960, 80),
            waits,
        ),
        ("the line is read behind the end", late.clone(), waits),
        (
            "the same, and a turn that nobody prompted comes behind it",
            later(late),
            waits,
        ),
        (
            "the line on a question that the turn that ran took in",
            takes_in((30_000, 0)),
            &["3500 Waits"],
        ),
        // The log alone takes that turn for the answer. The transcript gives no words for it.
        (
            "the same, and a turn that nobody prompted comes behind that one",
            later(takes_in((30_000, 0))),
            &["3500 Waits", "61010 Answered(60980)", "65320 Current"],
        ),
    ]);
}

/// The hooks were set up in the middle of the session, so the log knows nothing of the turn that runs as Hive asks.
#[test]
fn a_question_within_a_turn_that_the_log_does_not_know_is_answered_at_its_end() {
    let waits_for_the_end = [
        vec![
            (4_000, 60, Hook("PostToolUse", 1)),
            (4_500, 0, Sent(2)),
            (5_160, 30, Hook("Stop", 1)),
            (5_200, 1, Up(2)),
        ],
        plain(5_200, 2),
    ]
    .concat();
    let mut first_end = waits_for_the_end.clone();
    first_end.remove(0);
    let mut joins = takes_in((4_220, 2));
    joins.drain(..works().len());
    shows(vec![
        (
            "it takes the question in",
            joins,
            &["3500 Waits", "5190 Answered(5160)", "8900 Current"],
        ),
        (
            "its end comes first behind the question",
            waits_for_the_end,
            &["4500 Waits", "6210 Answered(6180)", "10520 Current"],
        ),
        (
            "its end is the first that the log has of it",
            first_end,
            &["4500 Waits"],
        ),
    ]);
}

/// The agent writes its handoff and goes on with the work in the same turn, which ends in one of several ways. The
/// transcript and the log are as the harness writes them. What it did behind the handoff nobody would know of, so no
/// handoff comes of it.
#[test]
fn an_agent_that_goes_on_behind_its_handoff_in_the_same_turn_gave_none() {
    /// How the turn ends.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Last {
        Nothing,
        Says(&'static str),
        Fails,
    }
    let line = |kind: &str, request: Option<&str>, content: Value| {
        json!({
            "type": kind, "timestamp": "2030-01-01T00:00:00.000Z", "sessionId": SESSION,
            "requestId": request, "message": {"role": kind, "content": content},
        })
    };
    let user = |content: Value| line("user", None, content);
    let agent = |request: &str, content: Value| line("assistant", Some(request), json!([content]));
    let calls = |id: &str, tool: &str| {
        json!({
            "type": "tool_use", "id": id, "name": tool,
            "input": {"file_path": "/work/orchard/gate.txt", "old_string": "open", "new_string": "shut"},
        })
    };
    let result =
        |id: &str| user(json!([{"type": "tool_result", "tool_use_id": id, "content": "done"}]));
    let says = |text: &str| json!({"type": "text", "text": text});
    let handoff = "## Goal\nMend the gate.\n## Done\nNothing yet.\n## Next\nEdit gate.txt.";
    for (is_taken_in, goes_on, last, expected) in [
        // The plain case, which gives the handoff.
        (true, false, Last::Nothing, Some(handoff)),
        (false, false, Last::Nothing, Some(handoff)),
        (true, true, Last::Nothing, None),
        (true, true, Last::Says(""), None),
        (true, true, Last::Says("It is shut."), Some("It is shut.")),
        (false, true, Last::Nothing, None),
        (true, true, Last::Fails, None),
        (false, false, Last::Fails, None),
    ] {
        let note = format!("{is_taken_in}, {goes_on}, {last:?}");
        let mut lines = vec![
            user(json!("Mend the gate.")),
            agent("r1", calls("t1", "Read")),
            result("t1"),
        ];
        if is_taken_in {
            lines.push(json!({
                "type": "attachment", "timestamp": "2030-01-01T00:00:00.000Z", "sessionId": SESSION,
                "attachment": {"type": "queued_command", "prompt": ask::prompt(), "commandMode": "prompt"},
            }));
        } else {
            lines.extend([agent("r1b", says("I looked.")), user(json!(ask::prompt()))]);
        }
        if goes_on || last == Last::Nothing {
            lines.push(agent("r2", says(handoff)));
        }
        if goes_on {
            lines.extend([agent("r2", calls("t2", "Edit")), result("t2")]);
        }
        match last {
            Last::Nothing => {}
            Last::Says(text) => lines.push(agent("r3", says(text))),
            Last::Fails => {
                let mut line = agent("r3", says("API Error: the limit is reached"));
                line["isApiErrorMessage"] = json!(true);
                line["message"]["model"] = json!("<synthetic>");
                lines.push(line);
            }
        }
        let mut gather = Gather::new(tools::of(&"claude-code".parse().expect("a harness")), None);
        for line in &lines {
            let givers = Givers {
                first: None,
                of: &|_| None,
            };
            gather.line(read(line.to_string().as_bytes(), Whose::Session), &givers);
        }

        let (mut items, turn, first) = if is_taken_in {
            (takes_in((4_220, 2)), 1, 4_220)
        } else {
            (answers(), 2, 20_120)
        };
        // Its end comes later, behind what it does.
        items.pop();
        if goes_on {
            items.extend([
                (first + 6_000, 60, Hook("PreToolUse", turn)),
                (first + 7_000, 60, Hook("PostToolUse", turn)),
            ]);
        }
        let end = if last == Last::Fails {
            "StopFailure"
        } else {
            "Stop"
        };
        items.push((first + 8_500, 60, Hook(end, turn)));
        let so_far = play(&items).1;
        let SoFar::Answered(answer) = so_far else {
            assert_eq!((so_far, last), (SoFar::Failed, Last::Fails), "{note}");
            continue;
        };
        assert_ne!(last, Last::Fails, "{note}");
        let looked = Still::Rests(Timestamp::MAX);
        let words = answer.words(looked, || gather.answer().map(str::to_owned));
        assert_eq!(
            words.as_ref().map(|words| words.as_str()),
            expected,
            "{note}"
        );
        let made = words.map(|words| {
            settle(For::Person, &Heard::Words(words), || {
                Sections::read("## Goal\nFrom a pack.")
            })
        });
        let is_handoff = made.map(|made| made.is_ok_and(|made| made.how == CarryHow::Handoff));
        let is_expected = expected.map(|text| text == handoff);
        assert_eq!(is_handoff, is_expected, "{note}");
    }
}
