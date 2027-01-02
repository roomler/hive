use std::fs;
use std::path::{Path, PathBuf};

use hive_adapter::{Cx, Input, Known, Tree};
use hive_claude::adapter::declaration;
use hive_claude::hooks;
use hive_claude::launch::stream::observe_begun;
use hive_core::clock::{Clock as _, SeededEntropy, SimulatedClock};
use hive_core::event::session::{HandedOff, Prompted};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, RANDOM_BYTES, RunId, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::{Duration, Timestamp};
use serde_json::{Value, json};

use crate::rotation::decide::Kept;
use crate::rotation::kept::{Documents, questions, reference};
use crate::rotation::listen::{Listening, SoFar};

/// Each file of Rust below `folder` that is no test, with its text.
fn sources(folder: &Path, found: &mut Vec<(PathBuf, String)>) {
    for entry in fs::read_dir(folder).expect("the folder reads") {
        let path = entry.expect("an entry").path();
        let name = path.file_name().unwrap_or_default();
        if path.is_dir() && name != "tests" {
            sources(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") && name != "tests.rs" {
            let text = fs::read_to_string(&path).expect("the file reads");
            found.push((path, text));
        }
    }
}

/// The harness names a turn by an id that it makes itself, and no log of Hive has that before a hook says it. So no code
/// here makes a turn of the id that Hive gave with a prompt: it would be one that never was, and no answer would ever be
/// heard of a real session.
#[test]
fn no_turn_is_made_of_the_id_that_hive_gave_its_prompt() {
    let mut found = Vec::new();
    sources(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    assert!(found.len() > 50, "the sources of the crate are read");
    for (path, text) in found {
        assert!(!text.contains("TurnId::derived"), "{}", path.display());
    }
}

/// The recorded sessions of Claude Code, each as the inputs of its hooks in their order.
fn recorded() -> Vec<(PathBuf, Vec<Value>)> {
    fn walk(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).expect("the fixtures read") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(&path, found);
            } else if path.file_name().is_some_and(|name| name == "hooks.jsonl") {
                found.push(path);
            }
        }
    }
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hive-claude/fixtures/hooks");
    let mut found = Vec::new();
    walk(&folder, &mut found);
    found.sort();
    let inputs = |path: PathBuf| {
        let text = fs::read_to_string(&path).expect("the recording reads");
        let lines = text.lines().map(|line| {
            let line: Value = serde_json::from_str(line).expect("a line of JSON");
            line["input"].clone()
        });
        let lines = lines.collect();
        (path, lines)
    };
    found.into_iter().map(inputs).collect()
}

/// A session that Hive launched.
struct Launched(Tree);

impl Known for Launched {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        Some(self.0)
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, _: SessionId) -> bool {
        false
    }
}

/// The log of a session, with who writes it down.
struct Log {
    clock: SimulatedClock,
    entropy: SeededEntropy,
    node: NodeId,
    known: Launched,
    listening: Listening,
    documents: Documents,
}

impl Log {
    fn new(question: &ExternalId) -> Self {
        let start = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let agent = AgentId::new(start, [3; RANDOM_BYTES]);
        let (run, session) = (
            RunId::new(start, [2; RANDOM_BYTES]),
            SessionId::new(start, [4; RANDOM_BYTES]),
        );
        Self {
            clock: SimulatedClock::new(start),
            entropy: SeededEntropy::new(7),
            node: NodeId::new(start, [1; RANDOM_BYTES]),
            known: Launched(Tree::new(run, agent, session)),
            listening: Listening::new(agent, question.clone()),
            documents: Documents::new(agent),
        }
    }

    fn takes(&mut self, events: &[Event]) {
        for event in events {
            self.listening.take(event);
            self.documents.take(event);
        }
    }

    /// An event that Hive writes itself.
    fn hive(&self, data: Data) -> Event {
        let at = self.clock.now();
        let Launched(tree) = &self.known;
        let fields = EventFields {
            id: EventId::new(at, [9; RANDOM_BYTES]),
            at,
            node: self.node,
            source: Source::Hive,
            run: Some(tree.run),
            agent: Some(tree.agent),
            session: Some(tree.session),
            turn: None,
            actor: None,
            data,
        };
        Event::new(fields).expect("an event")
    }

    fn writes(&mut self, data: Data) {
        let event = self.hive(data);
        self.takes(&[event]);
    }

    fn passes(&mut self, ms: u64) {
        let a_while = Duration::from_millis(ms).expect("a while");
        self.clock.advance(a_while);
    }

    /// A hook of the harness.
    fn hears(&mut self, input: &Value) {
        let bytes = serde_json::to_vec(input).expect("the input writes");
        let cx = Cx::new(self.node, &self.clock, &self.entropy, &self.known);
        let observed = hooks::observe(&declaration(), &bytes, &cx);
        self.takes(&observed.events);
    }

    /// What the adapter makes of the line with which the harness takes up the prompt `prompt`.
    fn taken_up(&self, session: &Value, prompt: &ExternalId) -> Vec<Event> {
        let line = json!({
            "type": "command_lifecycle", "command_uuid": prompt.reported(), "state": "started",
            "written_at": "2030-01-01T00:00:00.000Z", "session_id": session,
        });
        let line = serde_json::to_vec(&line).expect("the line writes");
        let session = session.as_str().expect("the id of the session");
        let session = ExternalId::from_reported(session).expect("an id");
        let input = Input::new(&Source::LaunchStream, &line);
        let cx = Cx::new(self.node, &self.clock, &self.entropy, &self.known);
        observe_begun(&declaration(), input, &session, prompt, &cx).events
    }

    /// The harness takes up the prompt `prompt`.
    fn is_taken_up(&mut self, session: &Value, prompt: &ExternalId) {
        let events = self.taken_up(session, prompt);
        self.takes(&events);
    }
}

/// Each prompt of each recorded session, taken for a question of Hive: what the adapter makes of the hooks of that
/// session says that it is answered at the end of the turn that took it in, and at no other one. The hooks name that turn
/// by the id of the harness alone. One of these prompts was typed while a call ran, and the turn that ran took it in. The
/// word of the stream that the prompt was taken up is invented, once before the hook of the prompt and once behind it.
#[test]
fn a_question_is_heard_as_answered_in_each_recorded_session() {
    let question = ExternalId::from_reported("5ede7d82-cbd1-4e6b-9fc9-cc56c499ae38");
    let question = question.expect("the id that Hive gave its prompt");
    let (mut answered, mut joined, mut stopped, mut cut_by_another) = (0, 0, 0, 0);
    for (path, inputs) in recorded() {
        let point = |input: &Value| input["hook_event_name"].as_str().unwrap_or("").to_owned();
        let prompts = (0..inputs.len()).filter(|at| point(&inputs[*at]) == "UserPromptSubmit");
        for (at, hook_first) in prompts.flat_map(|at| [(at, true), (at, false)]) {
            let turn = &inputs[at]["prompt_id"];
            assert!(
                turn.is_string(),
                "{}: the prompt has a turn",
                path.display()
            );
            let before = inputs[..at].iter().any(|input| input["prompt_id"] == *turn);
            let ends = |input: &Value| ["Stop", "Interrupt"].contains(&point(input).as_str());
            let of_it = |input: &Value| input["prompt_id"] == *turn && input["agent_id"].is_null();
            let Some(end) = (at..inputs.len()).find(|at| ends(&inputs[*at]) && of_it(&inputs[*at]))
            else {
                continue;
            };
            let note = format!("{}, the input {at}, {hook_first}", path.display());
            let mut log = Log::new(&question);
            let hears = |log: &mut Log, input: &Value| {
                log.passes(1_000);
                log.hears(input);
            };
            inputs[..at].iter().for_each(|input| hears(&mut log, input));
            log.writes(Prompted::new(Some(question.clone()), questions().remove(0)).into());
            let is_taken_up = |log: &mut Log| {
                log.passes(100);
                log.is_taken_up(&inputs[at]["session_id"], &question);
            };
            if !hook_first {
                is_taken_up(&mut log);
            }
            for (nth, input) in inputs[at..end].iter().enumerate() {
                assert_eq!(log.listening.so_far(), SoFar::Waits, "{note}");
                hears(&mut log, input);
                if nth == 0 && hook_first {
                    is_taken_up(&mut log);
                }
            }
            assert_eq!(log.listening.so_far(), SoFar::Waits, "{note}");
            hears(&mut log, &inputs[end]);
            if point(&inputs[end]) == "Interrupt" {
                // Another prompt can have cut it off, and the hook of that one comes first.
                let is_another = |input: &Value| {
                    point(input) == "UserPromptSubmit"
                        && input["prompt_id"] != *turn
                        && input["agent_id"].is_null()
                };
                let (expected, of_these) = if inputs[at..end].iter().any(is_another) {
                    (SoFar::Prompted, &mut cut_by_another)
                } else {
                    (SoFar::CutOff, &mut stopped)
                };
                assert_eq!(log.listening.so_far(), expected, "{note}");
                *of_these += 1;
                continue;
            }
            let SoFar::Answered(answer) = log.listening.so_far() else {
                panic!("{note}: {:?}", log.listening.so_far());
            };
            assert_eq!(answer.at(), log.clock.now(), "{note}");
            answered += 1;
            joined += u32::from(before);
            log.writes(
                HandedOff {
                    body: reference("## Goal"),
                    complete: true,
                }
                .into(),
            );
            assert_eq!(log.documents.kept().0, Kept::Current, "{note}");
            // The next turn of the agent is none of the question.
            let next = inputs[end..].iter().find(|input| {
                point(input) == "UserPromptSubmit"
                    && input["session_id"] == inputs[at]["session_id"]
            });
            if let Some(next) = next {
                hears(&mut log, next);
                assert_eq!(log.listening.so_far(), SoFar::Prompted, "{note}");
                assert_eq!(log.documents.kept().0, Kept::Behind, "{note}");
            }
        }
    }
    assert!(
        answered > 60 && joined > 0 && stopped > 0 && cut_by_another > 0,
        "{answered}, {joined}, {stopped}, {cut_by_another}"
    );
}

/// What came in a live session with four prompts of Hive, in the order and at the milliseconds of a sitting with Claude
/// Code 2.1.354. The second prompt came while a call ran: the turn that ran took it in, its hook has the id of that turn
/// and came before the word of the stream. The others came at rest, and the word of the stream came before their hook. The
/// command that the last one left in the background began a turn as it ended, which no prompt and no word of the stream
/// tells of.
#[test]
fn a_question_of_a_live_session_is_heard_as_answered_at_the_end_of_the_turn_that_took_it_in() {
    enum Comes {
        Sent(u8),
        TakenUp(u8),
        /// A hook of the turn, which the harness names.
        Hook(&'static str, u8),
    }
    use Comes::{Hook, Sent, TakenUp};
    let prompt = |nth: u8| {
        let text = format!("5ede7d82-cbd1-4e6b-9fc9-{nth:012}");
        ExternalId::from_reported(&text).expect("the id that Hive gave its prompt")
    };
    let hook = |point: &str, turn: u8| {
        json!({
            "hook_event_name": point, "session_id": SESSION, "cwd": "/work/orchard",
            "prompt_id": format!("a7c2f1de-0b34-4c55-8d16-{turn:012}"), "permission_mode": "default",
            "tool_name": "Bash", "tool_use_id": format!("toolu_{turn}"), "tool_input": {"command": "sleep 15"},
            "tool_response": {"stdout": "", "stderr": "", "interrupted": false}, "prompt": "orchard",
            "stop_hook_active": false,
        })
    };
    const SESSION: &str = "9b1e9c2d-7a40-4f3e-9d61-0c8a2f4b7e15";
    let came = [
        (0, Sent(1)),
        (120, TakenUp(1)),
        (240, Hook("UserPromptSubmit", 1)),
        (4_600, Hook("PreToolUse", 1)),
        (7_522, Sent(2)),
        (19_686, Hook("PostToolUse", 1)),
        (19_852, Hook("UserPromptSubmit", 1)),
        (19_900, TakenUp(2)),
        (20_842, Hook("Stop", 1)),
        (21_000, Sent(3)),
        (21_010, TakenUp(3)),
        (21_117, Hook("UserPromptSubmit", 3)),
        (23_000, Hook("Stop", 3)),
        (24_000, Sent(4)),
        (24_010, TakenUp(4)),
        (24_144, Hook("UserPromptSubmit", 4)),
        (26_000, Hook("PreToolUse", 4)),
        (26_500, Hook("PostToolUse", 4)),
        (28_000, Hook("Stop", 4)),
        (43_655, Hook("UserPromptSubmit", 5)),
        (44_452, Hook("Stop", 5)),
    ];
    // The question, the end that answers it, and what sends the agent on behind that.
    for (question, ends, again) in [
        (2, 20_842, 21_000),
        (3, 23_000, 24_000),
        (4, 28_000, 43_655),
    ] {
        let mut log = Log::new(&prompt(question));
        let (start, mut now) = (log.clock.now(), 0);
        for (ms, came) in &came {
            log.passes(ms - now);
            now = *ms;
            let asked = match came {
                Sent(nth) => {
                    let body = if *nth == question {
                        questions().remove(0)
                    } else {
                        reference("Go on.")
                    };
                    log.writes(Prompted::new(Some(prompt(*nth)), body).into());
                    *nth
                }
                TakenUp(nth) => {
                    log.is_taken_up(&json!(SESSION), &prompt(*nth));
                    *nth
                }
                Hook(point, turn) => {
                    log.hears(&hook(point, *turn));
                    *turn
                }
            };
            let so_far = log.listening.so_far();
            let note = format!("the question {question}, {ms} ms, {so_far:?}");
            if let SoFar::Answered(answer) = so_far {
                let end = Duration::from_millis(ends).expect("a while");
                assert_eq!(Some(answer.at()), start.checked_add(end), "{note}");
                assert!((ends..again).contains(ms), "{note}");
                let document = HandedOff {
                    body: reference("## Goal"),
                    complete: true,
                };
                log.documents.take(&log.hive(document.into()));
                assert_eq!(log.documents.kept().0, Kept::Current, "{note}");
            } else if *ms >= again {
                assert_eq!(so_far, SoFar::Prompted, "{note}");
                assert_eq!(log.documents.kept().0, Kept::Behind, "{note}");
            } else if *ms < ends && asked >= question {
                assert_eq!(so_far, SoFar::Waits, "{note}");
            } else {
                assert!(*ms < ends, "{note}");
            }
        }
    }
}

mod seen;
