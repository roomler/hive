//! The names of a harness that the log of the daemon repeats.
//!
//! The daemon says once that it was given a point of a hook, or an event of telemetry, that the
//! adapter does not read. The name of such a one is a word that the sender of the input chose, and
//! no matcher of the vault passed it: the log would keep a value that stood in its place. So the
//! daemon names those alone that Claude Code is known to have, each by the word that stands here,
//! and says of any other that one came, once for all of them.

/// The points of the hooks of Claude Code that the adapter does not read, in the order of their
/// names.
pub const POINTS: [&str; 20] = [
    "ConfigChange",
    "CwdChanged",
    "DirectoryAdded",
    "Elicitation",
    "ElicitationResult",
    "FileChanged",
    "InstructionsLoaded",
    "MessageDisplay",
    "Notification",
    "PostModelSwitch",
    "PostToolBatch",
    "PreCompact",
    "PreModelSwitch",
    "PreSkillShellCommand",
    "Setup",
    "TaskCompleted",
    "TaskCreated",
    "TeammateIdle",
    "WorktreeCreate",
    "WorktreeRemove",
];

/// The events of the telemetry of Claude Code that the adapter does not read, in the order of
/// their names, without the prefix.
pub const EVENTS: [&str; 24] = [
    "api_error",
    "api_request_body",
    "api_response_body",
    "api_retries_exhausted",
    "assistant_response",
    "at_mention",
    "auth",
    "compaction",
    "feedback_survey",
    "hook_execution_complete",
    "hook_execution_start",
    "hook_plugin_metrics",
    "hook_registered",
    "internal_error",
    "managed_settings_resolved",
    "mcp_server_connection",
    "permission_mode_changed",
    "plugin_installed",
    "plugin_loaded",
    "retention_sweep",
    "safety_event",
    "skill_activated",
    "subagent_completed",
    "system_prompt",
];

/// The word of `known` that `name` is, or `None`: the log repeats no other.
pub fn known(known: &[&'static str], name: &str) -> Option<&'static str> {
    known.iter().find(|known| **known == name).copied()
}

/// The line that a hook of `harness` was skipped at `point`, or at a point that is not known.
pub fn point_line(harness: &str, point: Option<&str>) -> String {
    match point {
        Some(point) => format!(
            "hive daemon: a hook of {harness} was skipped: the adapter does not read the point {point}, and later hooks at it are skipped without a word"
        ),
        None => format!(
            "hive daemon: a hook of {harness} was skipped: the adapter does not read its point, which is none that Hive knows, and later hooks at such points are skipped without a word"
        ),
    }
}

/// The line that a record of telemetry of `harness` was skipped, of `event`, or of an event that is
/// not known.
pub fn event_line(harness: &str, event: Option<&str>) -> String {
    match event {
        Some(event) => format!(
            "hive daemon: telemetry of {harness} was skipped in part: the adapter does not read the event {event}, and its later records are skipped without a word"
        ),
        None => format!(
            "hive daemon: telemetry of {harness} was skipped in part: the adapter does not read an event, which is none that Hive knows, and later records of such events are skipped without a word"
        ),
    }
}

#[cfg(test)]
mod tests {
    use hive_claude::hooks::point::HookPoint;

    use super::{EVENTS, POINTS, known};

    /// Each list holds a name once, in the order of the names, and no point that the adapter reads:
    /// a hook at such a point is never skipped, so its name there would hide a mistake.
    #[test]
    fn the_names_that_the_log_repeats_stand_once_and_in_order() {
        for names in [&POINTS[..], &EVENTS[..]] {
            assert!(names.is_sorted_by(|one, next| one < next), "{names:?}");
        }
        for point in HookPoint::READ {
            assert_eq!(known(&POINTS, point.name()), None);
        }
    }
}
