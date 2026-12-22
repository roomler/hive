//! The tests that every adapter passes, run on the adapter of Claude Code
//! ([`hive_adapter::adapter_suite!`]).
//!
//! The recording is one session that the person started, made by hand in the forms of the points
//! of the hooks and of the status line that the module docs of [`crate::hooks`] and
//! [`crate::statusline`] give, since the dialect of the test kit does not yet speak them. The
//! status line states the version that the suite asks for in its body, and each hook has it stated
//! beside it, as the launch of Hive does. The session starts, has one turn with one call of a tool
//! that asks, and ends. It holds no event of a worker: the suite holds every event that names a
//! session to the agent of that session, and a worker's events name the worker inside its session.
//! So the inputs of its worker name no id of it, as no recorded one does: they give no event, and
//! still ask the rule list at their points, which the suite asks of every point declared. The
//! tests of [`crate::hooks`] hold a worker's events. No transcript is recorded, since its reader is block B13's.

use hive_adapter::suite::{Controls, Recording, Take};
use hive_core::event::Source;
use serde_json::{Value, json};

use super::ClaudeCode;

/// The folder of the session, invented.
const FOLDER: &str = "/work/shop";

/// The harness's id of the prompt of the one turn, invented.
const PROMPT: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The harness's id of the one call, invented.
const CALL: &str = "toolu_01Hc7Qm2Vx9Lr4Tz8Np3Ks6W";

fn make() -> ClaudeCode {
    ClaudeCode::observing()
}

/// The adapter observes and controls nothing yet (block B32).
fn controls() -> Controls<ClaudeCode> {
    Controls::No
}

fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_else(|why| panic!("an input is JSON: {why}"))
}

fn recording(take: &Take) -> Recording {
    let hook = |mut input: Value| {
        input["session_id"] = Value::from(take.session.as_str());
        input["cwd"] = Value::from(FOLDER);
        (Source::Hook, bytes(&input))
    };
    let mut status = json!({
        "session_id": take.session,
        "cwd": FOLDER,
        "model": {"id": "a-model"},
        "effort": {"level": "medium"},
        "cost": {"total_cost_usd": 0},
        "context_window": {"context_window_size": 200_000, "current_usage": null},
    });
    if let Some(version) = &take.version {
        status["version"] = Value::from(version.as_str());
    }
    let call = |point: &str| {
        json!({
            "hook_event_name": point,
            "prompt_id": PROMPT,
            "tool_name": "Bash",
            "tool_use_id": CALL,
            "tool_input": {"command": "ls"},
        })
    };
    let worker = |point: &str| json!({"hook_event_name": point, "prompt_id": PROMPT, "agent_type": "looker"});
    let mut ran = call("PostToolUse");
    ran["duration_ms"] = Value::from(12);
    let mut asked = call("PermissionRequest");
    if let Some(asked) = asked.as_object_mut() {
        asked.remove("tool_use_id");
    }
    let inputs = vec![
        hook(json!({"hook_event_name": "SessionStart", "source": "startup", "model": "a-model"})),
        (Source::StatusLine, bytes(&status)),
        hook(json!({
            "hook_event_name": "UserPromptSubmit",
            "prompt_id": PROMPT,
            "prompt": "Deliver the ticket.",
        })),
        hook(call("PreToolUse")),
        hook(asked),
        hook(ran),
        hook(worker("SubagentStart")),
        hook(worker("SubagentStop")),
        hook(json!({"hook_event_name": "Stop", "prompt_id": PROMPT})),
        hook(json!({
            "hook_event_name": "SessionEnd",
            "prompt_id": PROMPT,
            "reason": "prompt_input_exit",
        })),
    ];
    Recording::new(inputs, None).with_stated(take.version.clone(), vec![Source::Hook])
}

hive_adapter::adapter_suite!(make, recording, controls);
