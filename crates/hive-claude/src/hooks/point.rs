//! The points at which Claude Code runs a hook, by the names that the harness gives them.
//!
//! The page "Hooks reference" of the documentation of Claude Code
//! (<https://code.claude.com/docs/en/hooks>) names more than thirty points. The adapter reads the
//! fifteen points of this module, and setup registers the hook for them and for no other, so that
//! the harness starts no process for a point whose input would only be skipped. A point that is
//! not here is skipped as one not read ([`super::not_read`]).
//!
//! The events of each point are in the table of the module doc of [`super`]. Of the points that
//! the recordings of releases 2.1.332 and 2.1.346 show, these are not read: `Setup`, which runs
//! before a session does anything; `PostToolBatch`, which follows the ends of its calls by
//! milliseconds and cannot tell a refused call from one that ran; `PreSkillShellCommand`, whose id
//! names no call; `Notification`, `MessageDisplay`, `PreCompact` and `PreModelSwitch`, which add
//! nothing that a kind holds; `PostModelSwitch`, whose model the next reading of the status line
//! gives; and `InstructionsLoaded`, which no reading needs.
//!
//! No input of a hook states the version of its harness. The launch of Hive states it beside the
//! hooks of its sessions, and a hook with none stated is observed and never steered. No event
//! takes a prompt's text, a tool's input or result, a message or an error's details: an event
//! never holds what was said. An ask of the rule list does ([`super::ask`]).

use hive_rules::contract::Point;

/// A point of the harness that the adapter reads.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum HookPoint {
    /// A session starts, is resumed, is cleared, compacted or forked.
    SessionStart,
    /// A session ends.
    SessionEnd,
    /// A prompt is submitted: by the person, or as the notice of a task that ended.
    UserPromptSubmit,
    /// A prompt that names a command is expanded, as a skill that the person types.
    UserPromptExpansion,
    /// A tool is about to run.
    PreToolUse,
    /// A tool ran.
    PostToolUse,
    /// A tool failed or was interrupted.
    PostToolUseFailure,
    /// The harness asks the person whether a tool may run.
    PermissionRequest,
    /// The harness refused a tool in its auto mode.
    PermissionDenied,
    /// A sub-agent starts.
    SubagentStart,
    /// A sub-agent stops.
    SubagentStop,
    /// The agent finished its answer.
    Stop,
    /// A turn ended on an error of the provider.
    StopFailure,
    /// A turn was interrupted.
    Interrupt,
    /// The context was compacted.
    PostCompact,
}

impl HookPoint {
    /// Every point that the adapter reads and setup registers, in the order of the module doc of
    /// [`super`].
    pub const READ: &'static [Self] = &[
        Self::SessionStart,
        Self::SessionEnd,
        Self::UserPromptSubmit,
        Self::UserPromptExpansion,
        Self::PreToolUse,
        Self::PostToolUse,
        Self::PostToolUseFailure,
        Self::PermissionRequest,
        Self::PermissionDenied,
        Self::SubagentStart,
        Self::SubagentStop,
        Self::Stop,
        Self::StopFailure,
        Self::Interrupt,
        Self::PostCompact,
    ];

    /// The point of the name that the harness writes in `hook_event_name`, or `None` for a point
    /// that the adapter does not read.
    pub fn named(name: &str) -> Option<Self> {
        Self::READ
            .iter()
            .copied()
            .find(|point| point.name() == name)
    }

    /// The name of the point, as the harness writes it and as a key under `hooks` of a settings
    /// file names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::SessionStart => "SessionStart",
            Self::SessionEnd => "SessionEnd",
            Self::UserPromptSubmit => "UserPromptSubmit",
            Self::UserPromptExpansion => "UserPromptExpansion",
            Self::PreToolUse => "PreToolUse",
            Self::PostToolUse => "PostToolUse",
            Self::PostToolUseFailure => "PostToolUseFailure",
            Self::PermissionRequest => "PermissionRequest",
            Self::PermissionDenied => "PermissionDenied",
            Self::SubagentStart => "SubagentStart",
            Self::SubagentStop => "SubagentStop",
            Self::Stop => "Stop",
            Self::StopFailure => "StopFailure",
            Self::Interrupt => "Interrupt",
            Self::PostCompact => "PostCompact",
        }
    }

    /// The point of a rule that this point of the harness is, where it is one. A hook of a tested
    /// version asks the rule list there, where the declaration names the point.
    pub fn rule_point(self) -> Option<Point> {
        match self {
            Self::UserPromptSubmit => Some(Point::PromptSubmitted),
            Self::PreToolUse => Some(Point::ToolAboutToRun),
            Self::PostToolUse => Some(Point::ToolResultBack),
            Self::PermissionRequest => Some(Point::PermissionRequested),
            Self::SubagentStart => Some(Point::WorkerAboutToStart),
            Self::SubagentStop => Some(Point::WorkerStopped),
            Self::Stop => Some(Point::AgentSaysDone),
            Self::SessionEnd => Some(Point::SessionAboutToClose),
            _ => None,
        }
    }

    /// Whether a rule may close this point: whether the reply of a hook can refuse there, so that a
    /// rule that fails closed refuses at it while the daemon is not reached. These are the prompt,
    /// the call of a tool and its permission, and the ends of a sub-agent and of a turn.
    ///
    /// Setup writes the hook of such a point as a command through the binary of Hive in every
    /// form, and never of the type `http`: a hook of that type whose daemon is down fails as an
    /// error that does not block, so the call goes on, while only the binary can answer a closed
    /// point when the daemon is not reached. The set is fixed and does not follow the rules in
    /// force, so a rule added later never meets a hook of the type `http` at a point that it
    /// closes.
    pub fn closable(self) -> bool {
        matches!(
            self,
            Self::UserPromptSubmit
                | Self::PreToolUse
                | Self::PermissionRequest
                | Self::SubagentStop
                | Self::Stop
        )
    }

    /// Whether the harness waits for the hook of this point. Setup writes `"async": true` for
    /// every other point, so that the harness goes on at once and the hook's time is never the
    /// person's.
    ///
    /// Four points wait. The end of a session waits, because the harness may end before a hook
    /// that it does not wait for has sent its input. `Stop` and `StopFailure` wait, because a run
    /// without a terminal ends an `async` hook that still runs at its teardown, and they are the
    /// last points before its end; the closings of a turn are made there too. `Interrupt` waits
    /// whatever setup writes, since the harness ignores `async` at that point.
    pub fn waits(self) -> bool {
        matches!(
            self,
            Self::SessionEnd | Self::Stop | Self::StopFailure | Self::Interrupt
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_point_is_named_back_by_its_name() {
        for point in HookPoint::READ {
            assert_eq!(HookPoint::named(point.name()), Some(*point));
        }
        for name in [
            "MessageDisplay",
            "Notification",
            "PostModelSwitch",
            "PreModelSwitch",
            "PostToolBatch",
            "PreSkillShellCommand",
            "PreCompact",
            "Setup",
            "sessionstart",
        ] {
            assert_eq!(HookPoint::named(name), None, "{name}");
        }
        assert_eq!(HookPoint::READ.len(), 15);
    }

    #[test]
    fn the_points_that_a_rule_can_close_are_those_whose_reply_can_refuse() {
        let closable: Vec<&str> = HookPoint::READ
            .iter()
            .filter(|point| point.closable())
            .map(|point| point.name())
            .collect();
        assert_eq!(
            closable,
            [
                "UserPromptSubmit",
                "PreToolUse",
                "PermissionRequest",
                "SubagentStop",
                "Stop",
            ]
        );
        for point in HookPoint::READ.iter().filter(|point| point.closable()) {
            assert!(
                point.rule_point().is_some(),
                "{}: a point that a rule can close is a point of a rule",
                point.name()
            );
        }
    }

    #[test]
    fn the_ends_of_a_turn_and_of_a_session_are_waited_for() {
        let waited: Vec<_> = HookPoint::READ.iter().filter(|p| p.waits()).collect();
        assert_eq!(
            waited,
            [
                &HookPoint::SessionEnd,
                &HookPoint::Stop,
                &HookPoint::StopFailure,
                &HookPoint::Interrupt,
            ]
        );
    }
}
