//! What Claude Code reads as the answer of the rule list to a hook, point by point, in the forms
//! of the page "Hooks reference" (<https://code.claude.com/docs/en/hooks>, "Decision control",
//! read on 2026-12-18).
//!
//! | Point (hook) | What an answer may do | The reply |
//! |---|---|---|
//! | `PromptSubmitted` (`UserPromptSubmit`) | refuse, hold, add context | refused or held: `{"decision":"block","reason":R}`; context: `hookSpecificOutput.additionalContext` |
//! | `ToolAboutToRun` (`PreToolUse`) | refuse, hold, rewrite, add context | refused: `permissionDecision` `deny` with `permissionDecisionReason`; held: `ask` with the reason, beside the rewrite and the context; rewrite: `updatedInput` with no decision, and the refusal of [`NOT_AN_INPUT`] where the rewrite is no object; context: `additionalContext` |
//! | `PermissionRequested` (`PermissionRequest`) | refuse, hold | refused: `decision` `{"behavior":"deny","message":R}`; held: nothing, so the harness asks the person and Hive's item stands |
//! | `ToolResultBack` (`PostToolUse`) | rewrite, add context | `updatedToolOutput`, `additionalContext` |
//! | `WorkerAboutToStart` (`SubagentStart`) | add context | `additionalContext` |
//! | `WorkerStopped` (`SubagentStop`), `AgentSaysDone` (`Stop`) | refuse, add context | `{"decision":"block","reason":R}`; context: `additionalContext` |
//!
//! Every object `hookSpecificOutput` names its point in `hookEventName`, as the page asks. The end
//! of a session takes no answer, and no other point is declared.
//!
//! At the ends of a turn and of a sub-agent, context alone keeps the agent working: Claude Code
//! goes on with the conversation so that the agent can act on it (the page, `Stop` and
//! `SubagentStop`). A rule that adds context there makes the agent take one more step.
//!
//! `updatedInput` replaces the whole input of the call, so a rewrite that is no JSON object would
//! leave the call without the input that the rule meant: the call is refused instead.
//!
//! A rewrite stands in the reply byte for byte as the rule gave it, and is never read into a value
//! and written again: a number keeps its digits, and half of a surrogate pair, a number past any
//! double and a deep nesting, all of which a harness can give and this build does not read, are no
//! reason to lose the rewrite while the log says that it was applied. A way to go
//! that a later contract adds has no form here until this module names it, and it is refused where
//! the point can refuse ([`UNREAD`]), so an answer that this build cannot give never lets pass what
//! the list may have stopped.
//!
//! The reply is empty bytes, which lets the harness go on, where the input stated no tested version
//! (no token), where the point takes no answer, and where the answer goes on with nothing to add.
//! A reply never says `allow`: the list never grants a permission ([`Go::On`]). A refusal is the whole
//! reply, with no context beside it, and so is a hold of a prompt. A call that is held runs once the
//! person says yes, as the rules left it: the page says of `updatedInput` that beside `ask` it shows the
//! changed input to the user, and of `additionalContext` that it stands beside the result of the call. So
//! both go with the hold of a call. Without them the person would let the call run that the rules had
//! changed. What a point cannot take of an answer is left out, and the rest of it is given: a refusal at a point that cannot refuse is the reply of its
//! rewrite and its context. The list gives no more than its point can take, and the reply holds
//! that again. Several texts of context are joined by a blank line.

use std::collections::BTreeMap;

use hive_adapter::{Capability, Tested};
use hive_rules::contract::{Answer, Can, Go, Point};
use serde::Serialize;
use serde_json::value::RawValue;
use serde_json::{Map, Value};

#[cfg(test)]
mod tests;

/// The reason of the refusal of a rewrite of the input of a call that is no JSON object.
pub const NOT_AN_INPUT: &str = "a rule of Hive rewrote the input of the call into something that is no object, so the call is refused";

/// The reason of the refusal of an answer whose way to go this build of Hive cannot give.
pub const UNREAD: &str = "the rule list answered in a way that this build of Hive cannot give to Claude Code, so the step is refused";

/// What each point of Claude Code lets an answer do, as the module doc lists it.
pub fn points() -> BTreeMap<Point, Can> {
    BTreeMap::from([
        (Point::PromptSubmitted, Can::new(true, true, false, true)),
        (Point::ToolAboutToRun, Can::new(true, true, true, true)),
        (
            Point::PermissionRequested,
            Can::new(true, true, false, false),
        ),
        (Point::ToolResultBack, Can::new(false, false, true, true)),
        (
            Point::WorkerAboutToStart,
            Can::new(false, false, false, true),
        ),
        (Point::WorkerStopped, Can::new(true, false, false, true)),
        (Point::AgentSaysDone, Can::new(true, false, false, true)),
    ])
}

/// What the hooks of Claude Code can do: block or rewrite, and change the result of the harness's
/// own tools (`updatedToolOutput`).
pub fn capabilities() -> [Capability; 2] {
    [Capability::BlockingHooks, Capability::RewriteOwnToolResult]
}

/// The name of the hook of a point, as `hookEventName` names it, for each point of [`points`].
fn hook_name(point: Point) -> Option<&'static str> {
    Some(match point {
        Point::PromptSubmitted => "UserPromptSubmit",
        Point::ToolAboutToRun => "PreToolUse",
        Point::PermissionRequested => "PermissionRequest",
        Point::ToolResultBack => "PostToolUse",
        Point::WorkerAboutToStart => "SubagentStart",
        Point::WorkerStopped => "SubagentStop",
        Point::AgentSaysDone => "Stop",
        _ => return None,
    })
}

/// The bytes that Claude Code reads as `answer` at `point`, for an input whose harness stated the
/// tested version of `tested` (the module doc).
pub fn reply(point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
    if tested.is_none() {
        return Vec::new();
    }
    let (Some(can), Some(name)) = (points().get(&point).copied(), hook_name(point)) else {
        return Vec::new();
    };
    let value = match &answer.go {
        Go::Refused { reason, .. } if can.refuse => refused(point, name, reason),
        // A call that waits for the person goes on as the rules left it.
        Go::Held { reason, .. } if can.hold && point == Point::ToolAboutToRun => {
            return match added(point, name, can, answer) {
                Ok(added) => written(&HookSpecific {
                    hook_specific_output: Added {
                        permission_decision: Some("ask"),
                        permission_decision_reason: Some(reason),
                        ..added
                    },
                }),
                Err(NotAnInput) => refused(point, name, NOT_AN_INPUT)
                    .map_or_else(Vec::new, |value| written(&value)),
            };
        }
        Go::Held { reason, .. } if can.hold => held(point, reason),
        // A refusal or a hold that the point cannot take is left out, and the rest is given.
        Go::Refused { .. } | Go::Held { .. } | Go::On => {
            return match went_on(point, name, can, answer) {
                Ok(went) => went.map_or_else(Vec::new, |went| written(&went)),
                Err(NotAnInput) => refused(point, name, NOT_AN_INPUT)
                    .map_or_else(Vec::new, |value| written(&value)),
            };
        }
        // A way to go that a later contract adds has no form here until this module names it.
        _ => unread(point, name, can),
    };
    value.map_or_else(Vec::new, |value| written(&value))
}

/// The bytes of a reply. Its keys are texts and its parts are JSON already, so none fails.
fn written(reply: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(reply).unwrap_or_default()
}

/// The reply that holds what an answer adds.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HookSpecific<'a> {
    hook_specific_output: Added<'a>,
}

/// What an answer adds, each part under its key in the page, and where it holds the call, that it does.
/// A rewrite is the raw text of the rule (the module doc).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Added<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    additional_context: Option<String>,
    hook_event_name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission_decision: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permission_decision_reason: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_input: Option<&'a RawValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_tool_output: Option<&'a RawValue>,
}

/// A rewrite of the input of a call that is no JSON object, at a point that can refuse.
struct NotAnInput;

/// The reply of an answer whose way to go this build cannot give: the refusal of [`UNREAD`] where
/// the point can refuse, and otherwise nothing.
fn unread(point: Point, name: &str, can: Can) -> Option<Value> {
    if can.refuse {
        refused(point, name, UNREAD)
    } else {
        None
    }
}

/// A JSON object of its members, in their order.
fn object<const N: usize>(members: [(&str, Value); N]) -> Value {
    Value::Object(
        members
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
    )
}

/// `{"hookSpecificOutput": {"hookEventName": name, ...members}}`.
fn specific(name: &str, members: Map<String, Value>) -> Value {
    let mut inner = Map::new();
    inner.insert("hookEventName".to_owned(), Value::from(name));
    inner.extend(members);
    object([("hookSpecificOutput", Value::Object(inner))])
}

/// The top-level block with its reason.
fn block(reason: &str) -> Value {
    object([
        ("decision", Value::from("block")),
        ("reason", Value::from(reason)),
    ])
}

/// The reply of a refusal at a point that can refuse.
fn refused(point: Point, name: &str, reason: &str) -> Option<Value> {
    Some(match point {
        Point::ToolAboutToRun => specific(
            name,
            Map::from_iter([
                ("permissionDecision".to_owned(), Value::from("deny")),
                ("permissionDecisionReason".to_owned(), Value::from(reason)),
            ]),
        ),
        Point::PermissionRequested => specific(
            name,
            Map::from_iter([(
                "decision".to_owned(),
                object([
                    ("behavior", Value::from("deny")),
                    ("message", Value::from(reason)),
                ]),
            )]),
        ),
        _ => block(reason),
    })
}

/// The reply of a hold at a point that can hold and that is no call of a tool. At the permission it is
/// nothing: the harness asks the person, and Hive's item stands beside its question.
fn held(point: Point, reason: &str) -> Option<Value> {
    match point {
        Point::PermissionRequested => None,
        _ => Some(block(reason)),
    }
}

/// The reply of an answer that goes on, as [`added`] gives it, and nothing where it adds nothing.
fn went_on<'a>(
    point: Point,
    name: &'a str,
    can: Can,
    answer: &'a Answer,
) -> Result<Option<HookSpecific<'a>>, NotAnInput> {
    let added = added(point, name, can, answer)?;
    let adds = added.additional_context.is_some()
        || added.updated_input.is_some()
        || added.updated_tool_output.is_some();
    Ok(adds.then_some(HookSpecific {
        hook_specific_output: added,
    }))
}

/// The rewrite and the context of an answer where the point takes them. A rewrite of the input of a call
/// that is no object is [`NotAnInput`] where the point can refuse, and is left out where it cannot.
fn added<'a>(
    point: Point,
    name: &'a str,
    can: Can,
    answer: &'a Answer,
) -> Result<Added<'a>, NotAnInput> {
    let mut added = Added {
        additional_context: (can.add_context && !answer.context.is_empty())
            .then(|| answer.context.join("\n\n")),
        hook_event_name: name,
        permission_decision: None,
        permission_decision_reason: None,
        updated_input: None,
        updated_tool_output: None,
    };
    if let Some(rewritten) = answer.rewritten.as_deref().filter(|_| can.rewrite) {
        match point {
            Point::ToolResultBack => added.updated_tool_output = Some(rewritten),
            // A raw value has no blanks around it.
            _ if rewritten.get().starts_with('{') => added.updated_input = Some(rewritten),
            _ if can.refuse => return Err(NotAnInput),
            _ => {}
        }
    }
    Ok(added)
}
