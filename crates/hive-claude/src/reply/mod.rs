//! What Claude Code reads as the answer of the rule list to a hook, point by point, in the forms
//! of the page "Hooks reference" (<https://code.claude.com/docs/en/hooks>, "Decision control",
//! read on 2026-12-18).
//!
//! | Point (hook) | What an answer may do | The reply |
//! |---|---|---|
//! | `PromptSubmitted` (`UserPromptSubmit`) | refuse, hold, add context | refused or held: `{"decision":"block","reason":R}`; context: `hookSpecificOutput.additionalContext` |
//! | `ToolAboutToRun` (`PreToolUse`) | refuse, hold, rewrite, add context | refused: `permissionDecision` `deny` with `permissionDecisionReason`; held: `ask` with the reason; rewrite: `updatedInput` with no decision, and the refusal of [`NOT_AN_INPUT`] where the rewrite is no object; context: `additionalContext` |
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
//! leave the call without the input that the rule meant: the call is refused instead. A way to go
//! that a later contract adds has no form here until this module names it, and it is refused where
//! the point can refuse ([`UNREAD`]), so an answer that this build cannot give never lets pass what
//! the list may have stopped.
//!
//! The reply is empty bytes, which lets the harness go on, where the input stated no tested version
//! (no token), where the point takes no answer, and where the answer goes on with nothing to add.
//! A reply never says `allow`: the list never grants a permission ([`Go::On`]). A refusal or a hold
//! is the whole reply, with no context beside it. What a point cannot take of an answer is left
//! out, and the rest of it is given: a refusal at a point that cannot refuse is the reply of its
//! rewrite and its context. The list gives no more than its point can take, and the reply holds
//! that again. Several texts of context are joined by a blank line.

use std::collections::BTreeMap;

use hive_adapter::{Capability, Tested};
use hive_rules::contract::{Answer, Can, Go, Point};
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
        Go::Held { reason, .. } if can.hold => held(point, name, reason),
        // A refusal or a hold that the point cannot take is left out, and the rest is given.
        Go::Refused { .. } | Go::Held { .. } | Go::On => went_on(point, name, can, answer),
        // A way to go that a later contract adds has no form here until this module names it.
        _ => unread(point, name, can),
    };
    value.map_or_else(Vec::new, |value| {
        serde_json::to_vec(&value).unwrap_or_default()
    })
}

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

/// The reply of a hold at a point that can hold. At the permission it is nothing: the harness asks
/// the person, and Hive's item stands beside its question.
fn held(point: Point, name: &str, reason: &str) -> Option<Value> {
    match point {
        Point::ToolAboutToRun => Some(specific(
            name,
            Map::from_iter([
                ("permissionDecision".to_owned(), Value::from("ask")),
                ("permissionDecisionReason".to_owned(), Value::from(reason)),
            ]),
        )),
        Point::PermissionRequested => None,
        _ => Some(block(reason)),
    }
}

/// The reply of an answer that goes on: its rewrite and its context where the point takes them,
/// and nothing where it adds neither. A rewrite of the input of a call that is no object is the
/// refusal of [`NOT_AN_INPUT`] where the point can refuse, and is left out where it cannot.
fn went_on(point: Point, name: &str, can: Can, answer: &Answer) -> Option<Value> {
    let mut members = Map::new();
    if can.rewrite
        && let Some(rewritten) = &answer.rewritten
        && let Ok(value) = serde_json::from_str::<Value>(rewritten.get())
    {
        match point {
            Point::ToolResultBack => {
                members.insert("updatedToolOutput".to_owned(), value);
            }
            _ if value.is_object() => {
                members.insert("updatedInput".to_owned(), value);
            }
            _ if can.refuse => return refused(point, name, NOT_AN_INPUT),
            _ => {}
        }
    }
    if can.add_context && !answer.context.is_empty() {
        members.insert(
            "additionalContext".to_owned(),
            Value::from(answer.context.join("\n\n")),
        );
    }
    (!members.is_empty()).then(|| specific(name, members))
}
