//! C8: the keyed kinds of the event against the surfaces of the first recording of Claude Code.
//!
//! A kind keyed by its occurrence derives the id of its event from the harness's own id of the
//! occurrence, so that every source that writes the kind gives one id for one fact. A source that
//! shows the occurrence with no such id and writes the kind anyway gives a second event for the
//! same fact. The table `TABLE` says, for each keyed kind and each surface that the recording
//! holds (the input of the hooks, the status line and the transcript), which field gives the key,
//! or that the surface shows the occurrence with no key, or that it shows none.
//!
//! The test holds the table to the fixtures that `tests/fixtures.rs` scrubbed. Each field that the
//! table names holds a key on every occurrence that its lines show. Two places that give the key of
//! one kind agree: the keys of the place that shows fewer occurrences are among those of the other.
//! The keys of a kind about the call of a tool are keys of that call. The lines that show an
//! occurrence with no key hold none of the keys that the other places give. And the table names
//! each keyed kind of `hive-core` once, but for those that Hive alone writes, so that a keyed kind added
//! later needs its row.
//!
//! What the rows show for the freeze:
//!
//! - **`agent.started`** has its key in the hook `SubagentStart`, the `agent_id` of the worker,
//!   and for a worker that runs in the background in the transcript as well, on the result of the
//!   call that launched it (`toolUseResult.agentId`).
//! - **`agent.finished`** has its key in the hook `SubagentStop` alone. The transcript shows the
//!   end of a worker in the background as the note that the harness sends as a prompt of its own
//!   (`origin.kind` `task-notification`), which holds no `agent_id`. A skill that runs forked
//!   stops with no start, so the keys of the ends are not all keys of starts.
//! - **`session.ended`** has its key in the hook `SessionEnd` alone, the `prompt_id` of the
//!   prompt at which the session ended (`session::Ended::reported`). A session that is taken up
//!   again and ends again ends at another prompt, under another key. An end at `/exit` names a
//!   prompt of its own, which no `turn.started` names, so the row is about no other kind. An end
//!   at no prompt, as of a session that took no input, has no key and a made id, which the daemon
//!   draws from the stamp of the shim, so that a hook that comes again writes no second end.
//! - **`permission.requested`** has its key on no surface. The hook `PermissionRequest` holds the
//!   call that waits, but not the id of the call, and neither the status line nor the transcript
//!   shows a request. So one source writes the kind with a made id (`writers.unidentified` of the
//!   declaration), or a reader of the hooks pairs the request with the `PreToolUse` of its call.
//! - **`permission.decided`** has its key in the hooks at the end of each call, `PostToolUse`,
//!   the `tool_use_id` of the call that was let run, and in the transcript, on the line of the
//!   result of the call, which also holds decisions that nobody was asked for, made by the
//!   settings.
//! - **`model_request.completed`** has its key in the transcript alone, and one request stands on
//!   as many lines as its answer has blocks.
//! - The other kinds of a request to the model did not occur in the recorded session.
//! - **`session.prompt_reached`** did not occur in it either: the person typed each of its prompts,
//!   and the kind is about a prompt that Hive gave. Its key is the `uuid` that Hive gave the prompt,
//!   and the harness gives it back on the output stream of a session that Hive launched, which is no
//!   surface of the recording.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use hive_core::event::Keying;
use hive_core::strategy::{HIVE_KEYED, examples};
use serde_json::Value;

/// A surface of the recording, as a fixture holds it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Surface {
    /// The input of each hook, in the line of the recorder: `{point, input, answer}`.
    Hooks,
    /// The input of the status-line command.
    StatusLine,
    /// The transcript of the session.
    Transcript,
}

impl Surface {
    const ALL: [Self; 3] = [Self::Hooks, Self::StatusLine, Self::Transcript];

    /// The fixture and the file that hold the surface, from the folder of this crate.
    fn file(self) -> (&'static str, &'static str) {
        match self {
            Self::Hooks => ("fixtures/hooks/first-session", "hooks.jsonl"),
            Self::StatusLine => ("fixtures/hooks/first-session", "status-line.jsonl"),
            Self::Transcript => ("fixtures/transcripts/first-session", "transcript.jsonl"),
        }
    }

    /// Each line of the surface that is not empty, with its number, read as JSON.
    fn lines(self) -> Vec<(usize, Value)> {
        let (fixture, file) = self.file();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(fixture)
            .join(file);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()));
        (1..)
            .zip(text.lines())
            .filter(|(_, line)| !line.trim().is_empty())
            .map(|(number, line)| {
                let value = serde_json::from_str(line).unwrap_or_else(|why| {
                    panic!("line {number} of {} is no JSON: {why}", path.display())
                });
                (number, value)
            })
            .collect()
    }
}

/// Which lines of a surface.
#[derive(Clone, Copy, Debug)]
enum Lines {
    /// Every line.
    Every,
    /// The lines of the recorder of the hooks of one point.
    Point(&'static str),
    /// The lines of the transcript of one type.
    Type(&'static str),
    /// The lines of the transcript that the harness sent of its own, of one kind of origin.
    Origin(&'static str),
    /// The lines that hold a value at a path (the doc of [`Place`]).
    Holding(&'static str),
}

impl Lines {
    fn pick(self, line: &Value) -> bool {
        let text = |key: &str| line.get(key).and_then(Value::as_str);
        match self {
            Self::Every => true,
            Self::Point(point) => text("point") == Some(point),
            Self::Type(kind) => text("type") == Some(kind),
            Self::Origin(kind) => at(line, "origin.kind")
                .first()
                .is_some_and(|origin| origin.as_str() == Some(kind)),
            Self::Holding(path) => !at(line, path).is_empty(),
        }
    }
}

/// A place that shows occurrences of a kind with their keys: its lines, the path in each line of
/// each occurrence (the line itself where it is empty), and the field of an occurrence that holds
/// its key. A path joins keys with `.`, and a key followed by `[]` takes each item of its list,
/// one followed by `[k=v]` each item whose `k` is the text `v`.
#[derive(Debug)]
struct Place {
    lines: Lines,
    each: &'static str,
    key: &'static str,
}

/// Where a surface gives the key of a kind.
#[derive(Debug)]
enum Key {
    /// The places that show occurrences of the kind, each occurrence with its key.
    In(&'static [Place]),
    /// The lines show occurrences of the kind with no id of them.
    Without(Lines),
    /// No line shows an occurrence of the kind. The recording holds none of the lines named here,
    /// which would show one.
    Unseen(&'static [Lines]),
}

/// A row of the table: a keyed kind, where each surface gives its key, and the kind whose keys
/// are its keys, where it is about an occurrence of that kind.
struct Row {
    kind: &'static str,
    of: Option<&'static str>,
    hooks: Key,
    status_line: Key,
    transcript: Key,
}

impl Row {
    fn keys(&self) -> [(Surface, &Key); 3] {
        [
            (Surface::Hooks, &self.hooks),
            (Surface::StatusLine, &self.status_line),
            (Surface::Transcript, &self.transcript),
        ]
    }
}

/// No line of the surface shows an occurrence of the kind, and none is named that would.
const NONE: Key = Key::Unseen(&[]);

/// The table of C8, in the order of the kinds.
const TABLE: &[Row] = &[
    // SubagentStart names the worker that it starts by its agent_id. The transcript names a worker
    // that runs in the background on the result of the call that launched it. The status line
    // names no worker.
    Row {
        kind: "agent.started",
        of: None,
        hooks: Key::In(&[Place {
            lines: Lines::Point("SubagentStart"),
            each: "input",
            key: "agent_id",
        }]),
        status_line: NONE,
        transcript: Key::In(&[Place {
            lines: Lines::Holding("toolUseResult.agentId"),
            each: "toolUseResult",
            key: "agentId",
        }]),
    },
    // SubagentStop names the worker that ends by its agent_id, and so does the stop of a skill that
    // runs forked, which has no start: so the keys of the ends are not all keys of starts. The
    // transcript shows the end of a worker in the background as a note of the harness, with no
    // agent_id.
    Row {
        kind: "agent.finished",
        of: None,
        hooks: Key::In(&[Place {
            lines: Lines::Point("SubagentStop"),
            each: "input",
            key: "agent_id",
        }]),
        status_line: NONE,
        transcript: Key::Without(Lines::Origin("task-notification")),
    },
    // Every input of a hook names its session, and SessionStart is its start. Every line of the
    // status line names it, and so does every line of the transcript but a snapshot of the history
    // of the files.
    Row {
        kind: "session.started",
        of: None,
        hooks: Key::In(&[Place {
            lines: Lines::Point("SessionStart"),
            each: "input",
            key: "session_id",
        }]),
        status_line: Key::In(&[Place {
            lines: Lines::Every,
            each: "",
            key: "session_id",
        }]),
        transcript: Key::In(&[Place {
            lines: Lines::Type("user"),
            each: "",
            key: "sessionId",
        }]),
    },
    // SessionEnd names the prompt at which the session ended. The end at `/exit` names a prompt
    // that no UserPromptSubmit names, so the end is about no other kind. An end at no prompt, of a
    // session that took no input, names none and has a made id; the first recording holds no such
    // end. Neither the status line nor the transcript shows an end.
    Row {
        kind: "session.ended",
        of: None,
        hooks: Key::In(&[Place {
            lines: Lines::Point("SessionEnd"),
            each: "input",
            key: "prompt_id",
        }]),
        status_line: NONE,
        transcript: NONE,
    },
    // UserPromptSubmit names the prompt that starts a turn: a prompt of the person, and each note
    // that a background worker finished, which the harness sends as a prompt of its own. The status
    // line names the prompt of the turn under way, once one has started. In the transcript the line
    // that starts a turn holds `turnPromptId` and names its prompt in `promptId`. The ids of a turn
    // that MessageDisplay gives (`turn_id`, `message_id`) stand on no other surface, and neither
    // does the prompt that SessionEnd names.
    Row {
        kind: "turn.started",
        of: None,
        hooks: Key::In(&[Place {
            lines: Lines::Point("UserPromptSubmit"),
            each: "input",
            key: "prompt_id",
        }]),
        status_line: Key::In(&[Place {
            lines: Lines::Holding("prompt_id"),
            each: "",
            key: "prompt_id",
        }]),
        transcript: Key::In(&[Place {
            lines: Lines::Holding("turnPromptId"),
            each: "",
            key: "promptId",
        }]),
    },
    // PreToolUse names each call, of the session's agent and of its workers. The transcript names
    // the calls of the session's agent, in the blocks of its answers. The calls of a worker stand
    // in the transcript of the worker, which is no file of a recording.
    Row {
        kind: "tool.called",
        of: None,
        hooks: Key::In(&[Place {
            lines: Lines::Point("PreToolUse"),
            each: "input",
            key: "tool_use_id",
        }]),
        status_line: NONE,
        transcript: Key::In(&[Place {
            lines: Lines::Type("assistant"),
            each: "message.content[type=tool_use]",
            key: "id",
        }]),
    },
    // PostToolUse names the end of each call, and PostToolBatch names the ends of a batch once
    // more. The transcript names the result of each call of the session's agent.
    Row {
        kind: "tool.finished",
        of: Some("tool.called"),
        hooks: Key::In(&[
            Place {
                lines: Lines::Point("PostToolUse"),
                each: "input",
                key: "tool_use_id",
            },
            Place {
                lines: Lines::Point("PostToolBatch"),
                each: "input.tool_calls[]",
                key: "tool_use_id",
            },
        ]),
        status_line: NONE,
        transcript: Key::In(&[Place {
            lines: Lines::Type("user"),
            each: "message.content[type=tool_result]",
            key: "tool_use_id",
        }]),
    },
    // PermissionRequest holds the call that waits, its tool and its input, and not the id of the
    // call. No other surface shows a request: the transcript holds only the decision. So no
    // surface of the recording gives the key of a request.
    Row {
        kind: "permission.requested",
        of: Some("tool.called"),
        hooks: Key::Without(Lines::Point("PermissionRequest")),
        status_line: NONE,
        transcript: NONE,
    },
    // A call that ran was let run: the hooks decide `allow` at the end of each call that ran,
    // keyed by the call (PostToolUse), whoever let it run. The transcript holds each decision on
    // the line of the result of its call (`permissionDecision`): by the person where the harness
    // asked, and by the settings where nobody was asked. PermissionDenied, which names the call
    // that auto mode refused, did not fire.
    Row {
        kind: "permission.decided",
        of: Some("tool.called"),
        hooks: Key::In(&[Place {
            lines: Lines::Point("PostToolUse"),
            each: "input",
            key: "tool_use_id",
        }]),
        status_line: NONE,
        transcript: Key::In(&[Place {
            lines: Lines::Holding("permissionDecision"),
            each: "message.content[type=tool_result]",
            key: "tool_use_id",
        }]),
    },
    // Each line of an answer of the model names its request in `requestId`, and an answer stands
    // on as many lines as it has blocks. MessageDisplay shows the text of an answer with no id of
    // its request, and the status line sums the whole session.
    Row {
        kind: "model_request.completed",
        of: None,
        hooks: Key::Without(Lines::Point("MessageDisplay")),
        status_line: NONE,
        transcript: Key::In(&[Place {
            lines: Lines::Type("assistant"),
            each: "",
            key: "requestId",
        }]),
    },
    // No request of the recorded session failed, was retried, was refused or fell back.
    Row {
        kind: "model_request.failed",
        of: None,
        hooks: NONE,
        status_line: NONE,
        transcript: NONE,
    },
    Row {
        kind: "model_request.retried",
        of: None,
        hooks: NONE,
        status_line: NONE,
        transcript: NONE,
    },
    Row {
        kind: "model_request.refused",
        of: None,
        hooks: NONE,
        status_line: NONE,
        transcript: NONE,
    },
    Row {
        kind: "model_request.fell_back",
        of: None,
        hooks: NONE,
        status_line: NONE,
        transcript: NONE,
    },
    // The key of a load is the key of the call that loaded the skill, and the recording holds no
    // call of the tool `Skill`, so no surface gives one. The person named a skill in a prompt
    // once. UserPromptExpansion shows that load with its prompt and no call, and the transcript
    // shows it on the two lines of that prompt whose origin is of the kind `plugin`: the prompt,
    // and the body that the harness put in for it. So one source writes such a load, with a made
    // id (`writers.unidentified` of the declaration). The status line shows no load.
    Row {
        kind: "skill.loaded",
        of: Some("tool.called"),
        hooks: Key::Without(Lines::Point("UserPromptExpansion")),
        status_line: NONE,
        transcript: Key::Without(Lines::Origin("plugin")),
    },
    // A prompt that Hive gave comes back on the output stream of the session that Hive launched, on a
    // line of the type `user` that holds the `uuid` that Hive gave it and is marked as a replay. Hive
    // did not launch the recorded session, so none of its prompts is one, and no surface shows an
    // occurrence. UserPromptSubmit names a prompt by the harness's own id, which is that of a turn.
    Row {
        kind: "session.prompt_reached",
        of: None,
        hooks: NONE,
        status_line: NONE,
        transcript: NONE,
    },
];

/// The values at a path inside a value (the doc of [`Place`]).
fn at<'a>(value: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut found = vec![value];
    for step in path.split('.').filter(|step| !step.is_empty()) {
        let (key, items) = match step.split_once('[') {
            Some((key, rest)) => (key, Some(rest.trim_end_matches(']'))),
            None => (step, None),
        };
        found = found
            .into_iter()
            .filter_map(|value| value.get(key))
            .flat_map(|inner| match items {
                None => vec![inner],
                Some(filter) => inner
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|item| {
                        filter.split_once('=').is_none_or(|(field, text)| {
                            item.get(field).and_then(Value::as_str) == Some(text)
                        })
                    })
                    .collect(),
            })
            .collect();
    }
    found
}

/// Every text inside a value.
fn texts<'a>(value: &'a Value, found: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => found.push(text),
        Value::Array(items) => items.iter().for_each(|item| texts(item, found)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, found)),
        _ => {}
    }
}

/// The keys that a place gives: each occurrence that its lines show holds its key, a text that is
/// not empty.
fn keys_at(
    kind: &str,
    surface: Surface,
    lines: &[(usize, Value)],
    place: &Place,
) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    let mut shown = 0;
    for (number, line) in lines.iter().filter(|(_, line)| place.lines.pick(line)) {
        for occurrence in at(line, place.each) {
            shown += 1;
            let key = at(occurrence, place.key)
                .first()
                .and_then(|key| key.as_str())
                .filter(|key| !key.is_empty());
            let Some(key) = key else {
                panic!(
                    "{kind}: line {number} of {surface:?} shows an occurrence with no {}",
                    place.key
                );
            };
            keys.insert(key.to_owned());
        }
    }
    assert!(
        shown > 0,
        "{kind}: no line of {surface:?} shows an occurrence at {place:?}"
    );
    keys
}

#[test]
fn each_keyed_kind_has_its_key_in_the_recording() {
    let keyed: Vec<&str> = examples()
        .iter()
        .filter(|event| event.data.keying() == Keying::Occurrence)
        .map(|event| event.data.name())
        // Hive writes these itself, with the id of the call that `tool.called` has.
        .filter(|name| !HIVE_KEYED.contains(name))
        .collect();
    let rows: Vec<&str> = TABLE.iter().map(|row| row.kind).collect();
    assert_eq!(
        rows, keyed,
        "the table of C8 names each keyed kind that the harness gives once, in the order of the kinds"
    );
    let surfaces: BTreeMap<Surface, Vec<(usize, Value)>> = Surface::ALL
        .into_iter()
        .map(|surface| (surface, surface.lines()))
        .collect();

    // The keys that each row gives, over all of its places.
    let mut given: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for row in TABLE {
        let mut places: Vec<(String, BTreeSet<String>)> = Vec::new();
        for (surface, key) in row.keys() {
            let lines = &surfaces[&surface];
            match key {
                Key::In(found) => {
                    for place in *found {
                        let keys = keys_at(row.kind, surface, lines, place);
                        places.push((format!("{surface:?} at {place:?}"), keys));
                    }
                }
                // Held below, once the keys of every row are known.
                Key::Without(_) => {}
                Key::Unseen(named) => {
                    for which in *named {
                        let shown: Vec<usize> = lines
                            .iter()
                            .filter(|(_, line)| which.pick(line))
                            .map(|(number, _)| *number)
                            .collect();
                        assert!(
                            shown.is_empty(),
                            "{}: {surface:?} shows no occurrence in the table, and its lines {shown:?} are of {which:?}",
                            row.kind
                        );
                    }
                }
            }
        }
        for (first, first_keys) in &places {
            for (second, second_keys) in &places {
                assert!(
                    first_keys.is_subset(second_keys) || second_keys.is_subset(first_keys),
                    "{}: {first} and {second} give two keys for one occurrence",
                    row.kind
                );
            }
        }
        given.insert(
            row.kind,
            places.into_iter().flat_map(|(_, keys)| keys).collect(),
        );
    }

    for row in TABLE {
        // The keys of the kind that this one is about, where it is about one.
        let of = row.of.map(|of| (of, &given[of]));
        if let Some((of, of_keys)) = of {
            assert!(
                given[row.kind].is_subset(of_keys),
                "{}: a key that no place of {of} gives",
                row.kind
            );
        }
        for (surface, key) in row.keys() {
            let Key::Without(which) = key else {
                continue;
            };
            let keys: BTreeSet<&str> = given[row.kind]
                .iter()
                .chain(of.into_iter().flat_map(|(_, keys)| keys.iter()))
                .map(String::as_str)
                .collect();
            assert!(
                !keys.is_empty(),
                "{}: another place gives the keys that the lines of {surface:?} hold none of",
                row.kind
            );
            let mut shown = 0;
            for (number, line) in surfaces[&surface]
                .iter()
                .filter(|(_, line)| which.pick(line))
            {
                shown += 1;
                let mut held = Vec::new();
                texts(line, &mut held);
                assert!(
                    !held.iter().any(|text| keys.contains(text)),
                    "{}: line {number} of {surface:?} holds a key, and the table says that it shows the occurrence with none",
                    row.kind
                );
            }
            assert!(
                shown > 0,
                "{}: no line of {surface:?} is of {which:?}",
                row.kind
            );
        }
    }
}
