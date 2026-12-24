//! The commands that act on a session: launch, prompt, interrupt and stop, and the setting of the
//! installation that they need (`docs/concepts/harness.md`, `docs/architecture.md`, section 5).
//!
//! Each is a command of [`crate::contract::command`]: a `POST` with the header that names it,
//! answered `202` with the event that records it. A launch is recorded as `session.launched`, a
//! prompt as `session.prompted`, an interrupt as `session.interrupted` and a stop as the end
//! `stopped` of `session.ended`. The router places a launched session, and `placement.decided`
//! says where; the body of a launch asks for no placement.
//!
//! The four need the installation's setting [`SETTING`] on, and so does `messages.send`
//! ([`crate::contract::messages`]), since a message becomes a prompt of a session. While it is off, the
//! door refuses each of them `422 command_refused` with a message that names the setting ([`off`]), once the
//! credential has passed, and before the server reads the values of its path, its query and its
//! body, or answers `501` for a resource that it does not serve
//! ([`crate::contract::door::admit`]). The door holds the setting off unless the daemon turns it
//! on, so a server of this build that launches nothing, the mock and the daemon of phase 1, refuses
//! all five.
//!
//! The brief of a launch and the text of a prompt are never empty: the body that holds an empty one
//! is not read.
//!
//! Answering a permission is a command of the inbox, and a rotation one of its own: neither is
//! here.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use hive_core::id::{ProjectId, RunId};
use hive_core::name::RoleName;

use super::error::{ErrorCode, Problem};
use super::routes::Route;

/// The name of the setting of the installation that the commands of this module and that of a message
/// need on.
pub const SETTING: &str = "steer";

/// The ids of the routes that need the setting [`SETTING`] on, in the order of the table: the four
/// commands of a session, and the one of a message, which becomes a prompt of a session.
pub const COMMANDS: &[&str] = &[
    "sessions.launch",
    "sessions.prompt",
    "sessions.interrupt",
    "sessions.stop",
    MESSAGE,
];

/// The one of [`COMMANDS`] that is no command of a session.
pub const MESSAGE: &str = "messages.send";

/// Whether `route` needs the setting [`SETTING`] on.
pub fn needs_setting(route: &Route) -> bool {
    COMMANDS.contains(&route.id)
}

/// The refusal of the command `route`, one of [`COMMANDS`], while the setting [`SETTING`] is off.
pub fn off(route: &Route) -> Problem {
    let nothing = if route.id == MESSAGE {
        "gives no message of an agent to another"
    } else {
        "launches, prompts, interrupts and stops no session"
    };
    Problem::new(
        ErrorCode::CommandRefused,
        format!("The setting {SETTING} of the installation is off, so this server {nothing}."),
    )
}

/// `POST /v1/sessions`: launch a session of a new agent. The command that records it as
/// `session.launched`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchBody {
    /// The project in which the session works.
    pub project: ProjectId,
    /// The run that its agent joins, or `null` for a run of its own that the launch starts, with
    /// the new agent as its coordinator.
    pub run: Option<RunId>,
    /// The role of its agent, by the name of the role's definition, or `null` for none.
    pub role: Option<RoleName>,
    /// The brief: the first prompt of the session.
    #[schemars(length(min = 1))]
    #[serde(deserialize_with = "filled")]
    pub brief: String,
}

/// `POST /v1/sessions/{session}/prompt`: a follow-up prompt into a live session. The command that
/// records it as `session.prompted`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PromptBody {
    /// The prompt.
    #[schemars(length(min = 1))]
    #[serde(deserialize_with = "filled")]
    pub text: String,
}

/// Reads a string that is not empty, as the document says of the brief of a launch and of the
/// text of a prompt, which the schema holds to a length of one or more.
pub(super) fn filled<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let text = String::deserialize(deserializer)?;
    if text.is_empty() {
        return Err(serde::de::Error::invalid_length(
            0,
            &"one character or more",
        ));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::routes::{Answer, Method, ROUTES, route};

    #[test]
    fn the_commands_that_need_steer_are_the_four_of_sessions_and_that_of_a_message() {
        let commands: Vec<&str> = ROUTES
            .iter()
            .filter(|route| needs_setting(route))
            .map(|route| route.id)
            .collect();
        assert_eq!(
            commands, COMMANDS,
            "COMMANDS is not in the order of the table"
        );
        let of_sessions: Vec<&str> = ROUTES
            .iter()
            .filter(|route| {
                route.resource.name() == "sessions" && matches!(route.answer, Answer::Accepted)
            })
            .map(|route| route.id)
            .chain([MESSAGE])
            .collect();
        assert_eq!(
            of_sessions, COMMANDS,
            "a command of sessions does not need the setting steer: name it in COMMANDS"
        );
        for id in COMMANDS {
            let route = route(id).unwrap_or_else(|| panic!("{id} is no route of the table"));
            assert!(
                route.method == Method::Post && matches!(route.answer, Answer::Accepted),
                "{id} is no command"
            );
            let of = if *id == MESSAGE {
                "messages"
            } else {
                "sessions"
            };
            assert_eq!(route.resource.name(), of, "{id} is not of {of}");
        }
    }

    #[test]
    fn a_command_on_one_session_lists_not_found_and_a_launch_does_not() {
        for id in COMMANDS.iter().filter(|id| **id != MESSAGE) {
            let route = route(id).unwrap_or_else(|| panic!("{id} is no route of the table"));
            let on_one = route.path.contains("{session}");
            assert_eq!(
                route.errors.contains(&ErrorCode::NotFound),
                on_one,
                "{id}: a command lists not_found where, and only where, its path names a session"
            );
        }
    }

    #[test]
    fn the_refusal_while_off_is_command_refused_and_names_the_setting() {
        for (id, nothing) in [
            ("sessions.launch", "stops no session."),
            (MESSAGE, "gives no message of an agent to another."),
        ] {
            let problem = off(route(id).expect("a route of the table"));
            assert_eq!(problem.error, ErrorCode::CommandRefused);
            assert_eq!(problem.status(), 422);
            let said = &problem.message;
            assert!(said.contains("setting steer"), "{id}: the setting: {said}");
            assert!(said.ends_with(nothing), "{id}: what is not done: {said}");
        }
    }

    #[test]
    fn a_body_is_read_strictly() {
        let project = "019af463-8f9b-7001-8203-040506070809";
        let launch: LaunchBody = serde_json::from_value(serde_json::json!({
            "project": project,
            "run": null,
            "role": "developer",
            "brief": "Write the tests.",
        }))
        .expect("a launch reads");
        assert_eq!(launch.brief, "Write the tests.");
        assert!(
            serde_json::from_value::<LaunchBody>(serde_json::json!({
                "project": project,
                "run": null,
                "role": null,
                "brief": "Go.",
                "actor": "someone",
            }))
            .is_err(),
            "a launch takes a field that it does not name"
        );
        assert!(
            serde_json::from_value::<PromptBody>(serde_json::json!({ "text": "Go on.", "to": 1 }))
                .is_err(),
            "a prompt takes a field that it does not name"
        );
        assert!(
            serde_json::from_value::<LaunchBody>(serde_json::json!({
                "project": project,
                "run": null,
                "role": null,
                "brief": "",
            }))
            .is_err(),
            "a launch takes an empty brief"
        );
        assert!(
            serde_json::from_value::<PromptBody>(serde_json::json!({ "text": "" })).is_err(),
            "a prompt takes an empty text"
        );
        let prompt: PromptBody = serde_json::from_value(serde_json::json!({ "text": "Go on." }))
            .expect("a prompt reads");
        assert_eq!(prompt.text, "Go on.");
    }
}
