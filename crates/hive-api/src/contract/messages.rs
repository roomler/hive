//! The command that sends a message from one agent to another (`docs/concepts/agent.md`).
//!
//! `POST /v1/messages`, `messages.send`, is a command of [`crate::contract::command`], recorded as
//! `agent.message_sent`.
//!
//! - **An agent sends it.** The sender is the agent of the session whose process sent the command, and
//!   the body names no sender. The person sends none: they prompt a session
//!   ([`crate::contract::launch`]). Where a server cannot tell which session a process is of, the
//!   command is `422 command_refused`. So is that of an agent that has ended, and of one that lives
//!   inside the session of another: Hive knows of no process of its own.
//! - **It stays within the run**, and goes to the agent that started the sender or to one that the
//!   sender started. `started`, `milestone`, `question`, `blocked` and `done` go up, and `answer`,
//!   `nudge`, `pause`, `resume`, `stop` and `rotate` go down.
//! - **It is the word of an agent.** The receiver is told which agent wrote it and that it gives no
//!   permission. It is never the word of the person, and no rule and no question of the inbox takes it
//!   for one. A text in which the sanitizer finds a secret is not masked: the command is
//!   `422 command_refused`, and nothing is kept. The text has no bound of its own: on purpose the one
//!   bound is that of the whole body, [`BODY_MOST`](super::door::BODY_MOST) bytes.
//! - **`202` says that it is kept**, and not that it was read. It reaches the receiver as a prompt when
//!   that takes one, and the generation after it where the receiver was rotated before.
//! - A message becomes a prompt of a session. So the door refuses the command `422 command_refused` while
//!   the setting [`steer`](super::launch::SETTING) is off, as it does those of a session
//!   ([`super::launch::COMMANDS`]).
//! - **There is a bound** to what waits for one agent, and to what two agents send each other until the
//!   person says a word to one of them or ticks a line of their tasks, or a line of such a task that no
//!   owner of the task wrote is ticked for the first time, by a script or by a verifier that does not
//!   stand below the owner. A second and higher bound of the two holds until the person says a word to
//!   one of them, whatever was ticked. Past either a
//!   message is `422 command_refused`, with the bound in the reason, but for one `done` and one
//!   `blocked`. No bound holds a `stop`. A second `stop` or `pause` is refused while the one before it
//!   waits to be read.
//! - A receiver that has ended, that lives inside the session of another agent, or whose harness does
//!   not say when a prompt reached it, gets none: `422 command_refused`. An id that names no agent is
//!   `404 not_found`.
//!
//! The resource is of phase 2. A server that does not serve it answers the route `501 not_built`, and
//! `GET /v1/installation` does not name it under `serves`.

use schemars::JsonSchema;
use serde::{Deserialize, Deserializer, Serialize};

use hive_core::event::agent::MessageType;
use hive_core::id::AgentId;

/// `POST /v1/messages`: send a message to an agent. The command that records it as
/// `agent.message_sent`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SendMessage {
    /// The agent that it goes to.
    pub to: AgentId,
    /// Its type.
    pub message: MessageType,
    /// Its words, or `null` where the type says enough. A `milestone`, a `question`, a `blocked`, an
    /// `answer` and a `nudge` say nothing without words, and are `422 command_refused` where they have
    /// none.
    #[serde(default, deserialize_with = "words")]
    #[schemars(length(min = 1))]
    pub text: Option<String>,
}

/// Reads words that are not empty, or none.
fn words<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let words: Option<String> = Option::deserialize(deserializer)?;
    if words.as_deref() == Some("") {
        return Err(serde::de::Error::invalid_length(
            0,
            &"one character or more",
        ));
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AGENT: &str = "019af463-8f9b-7007-8203-040506070809";

    #[test]
    fn a_message_names_its_receiver_its_type_and_its_words() {
        let value = json!({ "to": AGENT, "message": "nudge", "text": "Go on with the tests." });
        let sent: SendMessage = serde_json::from_value(value.clone()).expect("a message reads");
        assert_eq!(sent.message, MessageType::Nudge);
        assert_eq!(serde_json::to_value(&sent).expect("it is written"), value);
        let stop: SendMessage = serde_json::from_value(json!({ "to": AGENT, "message": "stop" }))
            .expect("a stop reads");
        assert_eq!(stop.text, None);
        let empty = json!({ "to": AGENT, "message": "stop", "text": "" });
        assert!(
            serde_json::from_value::<SendMessage>(empty).is_err(),
            "a message takes an empty text"
        );
    }

    /// Nobody names a sender: that is the agent whose process sent the command.
    #[test]
    fn a_message_names_no_sender() {
        for field in ["from", "actor", "agent"] {
            let mut value = json!({ "to": AGENT, "message": "nudge", "text": "Go on." });
            value[field] = json!(AGENT);
            assert!(
                serde_json::from_value::<SendMessage>(value).is_err(),
                "a message takes the field {field}"
            );
        }
        let unknown = json!({ "to": AGENT, "message": "order", "text": "Go on." });
        assert!(
            serde_json::from_value::<SendMessage>(unknown).is_err(),
            "a message takes a type that nobody knows"
        );
    }
}
