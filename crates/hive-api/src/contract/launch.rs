//! The commands that act on a session: launch, prompt, interrupt and stop, and the setting of the
//! installation that they need, with the two of [`super::rotation`] (`docs/concepts/harness.md`,
//! `docs/architecture.md`, section 5).
//!
//! Each is a command of [`crate::contract::command`]: a `POST` with the header that names it,
//! answered `202` with the event that records it. A launch is recorded as `session.launched`, a
//! prompt as `session.prompted`, an interrupt as `session.interrupted` and a stop as the end
//! `stopped` of `session.ended`. The body of a launch may name the workspace and the tier of the
//! session. The router places the rest, and `placement.decided` says where the session runs.
//!
//! The four need the installation's setting [`SETTING`] on, and so do the two of a rotation
//! ([`crate::contract::rotation`]) and `messages.send` ([`crate::contract::messages`]), since a message
//! becomes a prompt of a session. While it is off, the door refuses each of them `422 command_refused`
//! with a message that names the setting ([`off`]), once the credential has passed, and before the server
//! reads the values of its path, its query and its body, or answers `501` for a resource that it does not
//! serve ([`crate::contract::door::admit`]). The door holds the setting off unless the daemon turns it on,
//! so a server of this build that launches nothing, the mock and the daemon of phase 1, refuses them all.
//!
//! The brief of a launch and the text of a prompt are never empty: the body that holds an empty one
//! is not read.
//!
//! Answering a permission is a command of the inbox, and a rotation has commands of its own
//! ([`super::rotation`]): neither is here.

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use hive_core::id::{ProjectId, RunId, WorkspaceId};
use hive_core::name::RoleName;
use hive_core::placement::Tier;

use super::error::{ErrorCode, Problem};
use super::routes::Route;

/// The name of the setting of the installation that the commands of this module, those of a rotation and
/// that of a message need on.
pub const SETTING: &str = "steer";

/// The ids of the routes that need the setting [`SETTING`] on, in the order of the table: the
/// commands of a session and of an agent, and the one of a message, which becomes a prompt of a session.
pub const COMMANDS: &[&str] = &[
    "agents.rotate",
    "sessions.launch",
    "sessions.prompt",
    "sessions.interrupt",
    "sessions.stop",
    "sessions.continue",
    MESSAGE,
];

/// The one of [`COMMANDS`] that is no command of a session or an agent.
pub const MESSAGE: &str = "messages.send";

/// Whether `route` needs the setting [`SETTING`] on.
pub fn needs_setting(route: &Route) -> bool {
    COMMANDS.contains(&route.id)
}

/// The refusal of the command `route`, one of [`COMMANDS`], while the setting [`SETTING`] is off.
pub fn off(route: &Route) -> Problem {
    let nothing = match route.id {
        MESSAGE => "gives no message of an agent to another",
        "agents.rotate" => "rotates no agent",
        "sessions.continue" => "goes on with no session that ended",
        _ => "launches, prompts, interrupts and stops no session",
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
    /// The workspace of the project, on the node of the server, in whose folder the session runs, as
    /// `placement.decided` names it. Left out or `null` for the only one that the project has there:
    /// where it has several, or not this one, the launch is refused `422 command_refused`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<WorkspaceId>,
    /// The tier that the person gives the session, whose model and effort the router takes. Left out or
    /// `null` for the tier that the router gives. A budget can lower either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
    /// How many events of the log that are not known the person was shown before they said yes to this launch, as the
    /// installation gives their number. Left out or `null` where nobody was asked. While the log holds such events, a
    /// launch that does not carry their number as it is then is refused `422 command_refused`. A yes counts for this
    /// launch alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown_events: Option<NonZeroU32>,
}

impl LaunchBody {
    /// The launch of a session into `project` with `brief`, in a run of its own and in no role, that says nothing of
    /// what a launch may name. A caller sets what it names and takes the rest from here, so that the body can take
    /// another optional field.
    pub fn new(project: ProjectId, brief: String) -> Self {
        Self {
            project,
            run: None,
            role: None,
            brief,
            workspace: None,
            tier: None,
            unknown_events: None,
        }
    }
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
    /// Whether the person says that they know of another process in the session, such as their own terminal, and that
    /// the prompt goes in all the same. Both then write into one conversation, and neither sees what the other one
    /// said. So while the session holds `taken_since`, a server can refuse a prompt without this word,
    /// `422 command_refused`, and `parameter` of the answer names this field. Not every server of this revision does: a
    /// client that wants the person to know reads `taken_since` before it sends. The word takes that refusal away and no
    /// other one. It counts of a person alone, and for this prompt alone: a client sends it on the word of the person,
    /// and never by itself. It is `false` where it is left out.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub open_elsewhere: bool,
}

impl PromptBody {
    /// The prompt `text`, with nothing else said of it. A caller sets what it says and takes the rest from here, so
    /// that the body can take another optional field.
    pub fn new(text: String) -> Self {
        Self {
            text,
            open_elsewhere: false,
        }
    }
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
    fn the_commands_that_need_steer_are_those_of_sessions_and_agents_and_that_of_a_message() {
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
                ["agents", "sessions"].contains(&route.resource.name())
                    && matches!(route.answer, Answer::Accepted)
            })
            .map(|route| route.id)
            .chain([MESSAGE])
            .collect();
        assert_eq!(
            of_sessions, COMMANDS,
            "a command of a session or an agent does not need steer: name it in COMMANDS"
        );
        for id in COMMANDS {
            let route = route(id).unwrap_or_else(|| panic!("{id} is no route of the table"));
            assert!(
                route.method == Method::Post && matches!(route.answer, Answer::Accepted),
                "{id} is no command"
            );
        }
    }

    #[test]
    fn a_command_on_one_session_lists_not_found_and_a_launch_does_not() {
        for id in COMMANDS.iter().filter(|id| **id != MESSAGE) {
            let route = route(id).unwrap_or_else(|| panic!("{id} is no route of the table"));
            let on_one = !route.path_params.is_empty();
            assert_eq!(
                route.errors.contains(&ErrorCode::NotFound),
                on_one,
                "{id}: a command lists not_found where, and only where, its path names something"
            );
        }
    }

    #[test]
    fn the_refusal_while_off_is_command_refused_and_names_the_setting() {
        for (id, nothing) in [
            ("sessions.launch", "stops no session."),
            ("agents.rotate", "rotates no agent."),
            ("sessions.continue", "goes on with no session that ended."),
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

    /// A prompt says that the session is open elsewhere, or it does not. One that does not is written as before the word
    /// was there, so that a server of an earlier revision takes it.
    #[test]
    fn a_prompt_may_say_that_the_session_is_open_elsewhere_too() {
        let reads = |body: serde_json::Value| serde_json::from_value::<PromptBody>(body).ok();
        let bare = serde_json::json!({"text": "Now the tests."});
        let prompt = reads(bare.clone()).expect("a prompt reads");
        assert!(!prompt.open_elsewhere, "nobody said it");
        assert_eq!(PromptBody::new(prompt.text.clone()), prompt);
        assert_eq!(serde_json::to_value(&prompt).expect("it writes"), bare);
        let said = serde_json::json!({"text": "Now the tests.", "open_elsewhere": true});
        let prompt = reads(said.clone()).expect("a prompt reads");
        assert!(prompt.open_elsewhere, "the person said it");
        assert_eq!(serde_json::to_value(&prompt).expect("it writes"), said);
        for wrong in [
            serde_json::json!({"text": "Now the tests.", "open_elsewhere": null}),
            serde_json::json!({"text": "Now the tests.", "open_elsewhere": "yes"}),
            serde_json::json!({"text": "", "open_elsewhere": true}),
            serde_json::json!({"open_elsewhere": true}),
        ] {
            assert_eq!(reads(wrong.clone()), None, "{wrong}");
        }
    }

    /// A launch may name its workspace, its tier and how many events that are not known its person was shown. One that
    /// names none of them reads as before, and is written without them, so that a server of an earlier revision takes
    /// it. A tier is one of the five names, and nobody was shown a number of none.
    #[test]
    fn a_launch_may_name_its_workspace_its_tier_and_the_events_that_are_not_known() {
        let bare = serde_json::json!({
            "project": "019af463-8f9b-7001-8203-040506070809",
            "run": null,
            "role": null,
            "brief": "Write the tests.",
        });
        let launch: LaunchBody = serde_json::from_value(bare.clone()).expect("a launch reads");
        assert_eq!((launch.workspace, launch.tier), (None, None));
        assert_eq!(launch.unknown_events, None);
        assert_eq!(
            LaunchBody::new(launch.project, launch.brief.clone()),
            launch
        );
        assert_eq!(serde_json::to_value(&launch).expect("it writes"), bare);
        let mut named = bare.clone();
        named["workspace"] = serde_json::json!("019af463-8f9b-7002-8203-040506070809");
        named["tier"] = serde_json::json!("deep");
        named["unknown_events"] = serde_json::json!(2);
        let launch: LaunchBody = serde_json::from_value(named.clone()).expect("a launch reads");
        assert_eq!(launch.tier, Some(Tier::Deep));
        assert_eq!(launch.unknown_events.map(NonZeroU32::get), Some(2));
        assert_eq!(serde_json::to_value(&launch).expect("it writes"), named);
        for (name, value, what) in [
            (
                "tier",
                serde_json::json!("cheapest"),
                "a tier of another name",
            ),
            ("unknown_events", serde_json::json!(0), "a number of none"),
        ] {
            let mut other = named.clone();
            other[name] = value;
            assert!(
                serde_json::from_value::<LaunchBody>(other).is_err(),
                "{what}"
            );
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
