//! What a hook of a tested version asks of the rule list: the subject of its point, taken from the
//! same input as its events. And what a session asks to do in a request for a permission.
//!
//! | Point | Subject |
//! |---|---|
//! | `UserPromptSubmit` | the prompt's text; typed by nobody where it is the notice of a task ([`TASK_NOTIFICATION`](super::payload::TASK_NOTIFICATION)), and else by the person |
//! | `PreToolUse`, `PermissionRequest` | the call: the tool, its class, and `tool_input` |
//! | `PostToolUse` | the result: the tool, its class, and `tool_response` |
//! | `SubagentStart` | the worker: the whole input of the hook, since the point gives no input of the spawn. Its type is a word of the harness and not a role of Hive, and it names no model |
//! | `SubagentStop`, `Stop` | nothing more than the point |
//!
//! This is the one place where the reading of a hook takes what was said, and none of it goes into
//! an event. A rule may match on it: it goes into the ask, which the daemon answers and drops, and
//! is read only for an input that asks. And the person decides on it: the `tool_input` of a
//! `PermissionRequest`, of any version, goes beside the events into
//! [`Observed::asked`](hive_adapter::Observed::asked), byte for byte as the harness wrote it
//! ([`call_asked`]). It is JSON, so what an agent wrote into one value of it looks like no other
//! value. Of every other input of no tested version no text is taken.
//!
//! A key that is not there, or a prompt of another form than text, reads as nothing, `null` or the
//! empty text, and the point is asked all the same: a rule that refuses a tool by its name does so
//! whatever its input. A call that names no tool, or a name that is no id, is no call that a rule
//! could read, and asks nothing. Nor does the stop of an agent that the harness runs for itself,
//! which never started as a worker ([`OWN_AGENT`](super::OWN_AGENT)).
//!
//! Half of a character, as a cut text ends with, is U+FFFD in a prompt and in the name of a tool. In
//! the input of a call and in a result it stays as the harness wrote it, so that a rule sees that a
//! part of the call cannot be read. It stays in what the person decides on too, as the escape that it
//! is written with: there it is told from a U+FFFD that the agent wrote.

use hive_core::id::ExternalId;
use hive_rules::contract::{Subject, Typed};
use hive_rules::guard::halves::made_whole;
use serde::Deserialize;
use serde_json::value::RawValue;

use super::class;
use super::payload::{Common, Payload};
use super::point::HookPoint;

/// The keys of what was said, each of any form.
#[derive(Deserialize, Default)]
struct Said {
    #[serde(default)]
    prompt: Option<Box<RawValue>>,
    #[serde(default)]
    tool_input: Option<Box<RawValue>>,
    #[serde(default)]
    tool_response: Option<Box<RawValue>>,
}

/// The subject of the ask of an input that reads as `payload` at `point`, or `None` where there is
/// nothing to ask (the module doc).
pub(super) fn subject(
    point: HookPoint,
    common: &Common,
    payload: &Payload,
    bytes: &[u8],
) -> Option<Subject> {
    let said = || serde_json::from_slice::<Said>(bytes).unwrap_or_default();
    Some(match payload {
        Payload::Prompt { notice } => Subject::Prompt {
            text: said()
                .prompt
                .and_then(|prompt| serde_json::from_str(&made_whole(prompt.get())).ok())
                .unwrap_or_default(),
            typed: if *notice {
                Typed::Nobody
            } else {
                Typed::Person
            },
        },
        Payload::ToolCall {
            tool_name, server, ..
        }
        | Payload::PermissionAsked { tool_name, server } => {
            let name = tool_name.as_deref()?;
            Subject::ToolCall {
                tool: ExternalId::from_reported(name).ok()?,
                class: class::class_of(name, server.as_deref()),
                input: or_null(said().tool_input),
            }
        }
        Payload::ToolDone { tool_name, .. } => {
            let name = tool_name.as_deref()?;
            Subject::ToolResult {
                tool: ExternalId::from_reported(name).ok()?,
                class: class::class_of(name, None),
                output: or_null(said().tool_response),
            }
        }
        Payload::Worker if point == HookPoint::SubagentStart => Subject::Spawn {
            role: None,
            model: None,
            input: serde_json::from_slice(bytes).ok()?,
        },
        Payload::Worker if common.agent_type.as_deref() == Some("") => return None,
        Payload::Worker | Payload::Stopped { .. } => Subject::Lifecycle,
        _ => return None,
    })
}

/// What the call of a `PermissionRequest` would do: its `tool_input`, byte for byte, or `None` where
/// the input holds none.
pub(super) fn call_asked(bytes: &[u8]) -> Option<String> {
    let said: Said = serde_json::from_slice(bytes).ok()?;
    said.tool_input.map(|input| input.get().to_owned())
}

/// The value, or `null` where the input holds none.
fn or_null(value: Option<Box<RawValue>>) -> Box<RawValue> {
    value.unwrap_or_else(|| RawValue::NULL.to_owned())
}
