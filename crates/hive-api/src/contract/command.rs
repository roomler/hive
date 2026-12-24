//! The rules for commands and their answers, fixed now and served from phase 2, so that a command
//! fits into what phase 1 built without a change to it.
//!
//! - A command is a `POST` to a path of its resource: `/v1/<resource>/{id}/<verb>`, such as
//!   `/v1/inbox/{item}/answer` or `/v1/runs/{run}/stop`, or `/v1/<resource>` for one that makes a
//!   thing. Its body is one JSON object of the command's own facts, read strictly
//!   ([`crate::contract::door::read_body`]).
//! - A command never names its actor. Its actor is the actor of the credential that passed the door
//!   ([`crate::contract::door::admit`]), and the event that records it carries that actor. No type
//!   of a request has a field `actor`, and a test holds that over the schema of the body of every
//!   route. The door reads no header that names an actor. The commands of a task that Hive keeps and that
//!   of a message differ in one thing: where the process of a session sends one, its actor is the agent of
//!   that session, whatever credential it carries ([`crate::contract::kept_tasks`],
//!   [`crate::contract::messages`]).
//! - A command carries the header [`COMMAND`]: a UUID of version 7 that the client makes once per
//!   command ([`command_id`]). The server keeps the answer of each for at least
//!   [`KEPT_HOURS`]. The same id again gives the same answer. The same id with another path or body,
//!   or a command checked against a state that another command has changed since, is
//!   `409 command_conflict` ([`ErrorCode::CommandConflict`](crate::contract::error::ErrorCode::CommandConflict)). So a client that lost an answer sends the command again and nothing
//!   happens twice.
//! - A command that the server takes is answered `202` with [`Accepted`]: the event that records
//!   it, and the cursor after which that event appears on the live stream. The command that sets a
//!   budget says more beside it ([`crate::contract::budgets`]), and the one that makes a task names the
//!   task ([`crate::contract::kept_tasks`]). The one that says that a project moved is
//!   recorded by no event, and its answer names none ([`crate::contract::project_moves`]). A change of a
//!   task may be recorded by two, and its answer names the later one ([`crate::contract::kept_tasks`]). A command that a check
//!   before writing refuses, such as an answer that does not fit its question, is
//!   `422 command_refused`, with the rule in the message.
//! - The codes `command_conflict` and `command_refused` and the answer `202`
//!   ([`Answer::Accepted`](crate::contract::routes::Answer::Accepted)) join the contract in
//!   revision 9, ahead of the first command. A client of an earlier revision reads the codes as
//!   `other`. The first commands are those of `secrets` ([`crate::contract::secrets`]),
//!   in revision 10, and those of a session ([`crate::contract::launch`]), in revision 12.
//! - Beside the two routes of the door, only a command takes a `POST`, and a route is a command
//!   where it answers `202` ([`crate::contract::routes::Answer::is_command`]). Every other `POST`
//!   is `405`, or `501` under a reserved resource and for a command of a resource that the server
//!   does not serve yet ([`crate::contract::door::Reached::Refused`]). A command of a session, and
//!   that of a message, is `422 command_refused` at the door while the setting steer is off.
//! - The command `use` of `secrets` is the one exception to the rule of the actor: its event
//!   carries the tree of the grant that it names and no actor ([`crate::contract::secrets`]).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::event::EventId;

use super::cursor::{AnyUuid, Cursor};

/// The header that names a command.
pub const COMMAND: &str = "Hive-Command";

/// What the header [`COMMAND`] holds, as the document says it.
pub const COMMAND_ABOUT: &str = "The id of the command: a UUID of version 7 that the client makes once for the command and sends again with the same command. The same id again gives the same answer, and the same id with another body is 409 command_conflict.";

/// The form of the header [`COMMAND`]: a UUID of version 7 in its lower-case hyphenated text, the
/// text that [`command_id`] reads.
pub const COMMAND_PATTERN: &str = "^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[0-9a-f]{4}-[0-9a-f]{12}$";

/// The least time, in hours, for which the server keeps the answer of a command by its id.
pub const KEPT_HOURS: u32 = 24;

/// The id of a command, as the header [`COMMAND`] gives it: a UUID of version 7 in its lower-case
/// hyphenated text, or `None` for any other text.
pub fn command_id(header: &str) -> Option<AnyUuid> {
    let id: AnyUuid = header.parse().ok()?;
    (id.0.get_version_num() == 7).then_some(id)
}

/// The answer to a command that the server took.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Accepted {
    /// The id of the command, as its header named it.
    pub command: AnyUuid,
    /// The event that records it, with its actor.
    pub event: EventId,
    /// The cursor of that event: the live stream after the cursor before it gives it.
    pub cursor: Cursor,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_named_by_a_uuid_of_version_7_in_its_one_text() {
        let v7 = "019af463-8f9b-7001-8203-040506070809";
        let pattern =
            regex::Regex::new(COMMAND_PATTERN).expect("the form of a command is a pattern");
        assert_eq!(
            command_id(v7)
                .expect("a v7 id is the id of a command")
                .0
                .to_string(),
            v7
        );
        for bad in [
            "1b4e28ba-2fa1-41d2-883f-0016d3cca427",
            "019AF463-8F9B-7001-8203-040506070809",
            "{019af463-8f9b-7001-8203-040506070809}",
            "019af4638f9b70018203040506070809",
            "urn:uuid:019af463-8f9b-7001-8203-040506070809",
            "",
        ] {
            assert_eq!(command_id(bad), None, "{bad:?} names a command");
            assert!(
                !pattern.is_match(bad),
                "COMMAND_PATTERN takes {bad:?}, which command_id refuses"
            );
        }
        assert!(
            pattern.is_match(v7),
            "COMMAND_PATTERN refuses {v7}, which command_id reads"
        );
    }

    #[test]
    fn an_accepted_command_names_its_event_and_its_cursor() {
        let text = r#"{"command":"019af463-8f9b-7001-8203-040506070809","event":"019af463-8f9b-7007-8203-040506070809","cursor":"m1.ab.9"}"#;
        let accepted: Accepted =
            serde_json::from_str(text).expect("the JSON of the test reads as its type");
        assert_eq!(
            serde_json::to_string(&accepted).expect("a value of the test writes as JSON"),
            text
        );
    }
}
