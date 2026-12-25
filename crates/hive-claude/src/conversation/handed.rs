//! The id under which a prompt was handed to Claude Code on its stream, as a line of the transcript
//! names it.
//!
//! A program that starts the harness and writes prompts into its stream gives each an id of its own
//! (`crate::steer::prompt`). The harness writes that id into the line of the prompt, and nothing in
//! that line says who gave the prompt:
//!
//! | The prompt | Its line | Where the id stands |
//! |---|---|---|
//! | came while no turn ran | `user` | `uuid` |
//! | came while a turn ran, and that turn took it in | `attachment`, `queued_command` | `source_uuid` of the attachment, whose line has an id of its own |
//!
//! Each `user` line has a `uuid`, also that of a prompt which was typed, so an id says by itself
//! nothing of who gave the prompt or how it came. Only whoever handed prompts over knows its own ids
//! again, by its own record.

use hive_adapter::Whose;
use hive_core::id::ExternalId;

use super::{By, Fields, giver, is, is_absent, object, queued, string, value};

/// The id under which the prompt of the line `line`, one of the transcript of a session, was handed to
/// the harness, or `None` where the line is no prompt of the session itself or names who gave it.
pub fn handed(line: &[u8]) -> Option<ExternalId> {
    let fields: Fields<'_> = value(std::str::from_utf8(line).ok()?)?;
    // A line of a worker that the harness runs within the session.
    if is(&fields, "isSidechain", "true") || !is_absent(&fields, "subtype") {
        return None;
    }
    let id = match string(&fields, "type")?.as_str() {
        "user" => {
            let prompt = is_absent(&fields, "origin")
                && (is_absent(&fields, "isMeta") || is(&fields, "isMeta", "false"))
                && giver(&fields, Whose::Session) == By::Unstated
                && !is(&fields, "isCompactSummary", "true");
            prompt.then(|| string(&fields, "uuid"))?
        }
        "attachment" => {
            let attachment = object(&fields, "attachment")?;
            // Where the attachment does not hold the prompt, the words of the line are the harness's.
            let prompt = string(&attachment, "type")? == "queued_command"
                && is_absent(&attachment, "origin")
                && queued(&fields, &attachment).is_some();
            prompt.then(|| string(&attachment, "source_uuid"))?
        }
        _ => None,
    };
    ExternalId::from_reported(&id?).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const GIVEN: &str = "1b4e28ba-2fa1-41d2-883f-0016d3cca427";
    const OF_THE_LINE: &str = "9d6c1f0e-3a52-4c7b-8e14-5f20a1b2c3d4";

    fn of(line: &Value) -> Option<String> {
        let id = handed(line.to_string().as_bytes())?;
        Some(id.as_str().to_owned())
    }

    /// `line` with `value` in the place that `path` names.
    fn with(mut line: Value, path: &str, value: Value) -> Value {
        let (parent, name) = path.rsplit_once('/').expect("a path");
        line.pointer_mut(parent).expect("its parent")[name] = value;
        line
    }

    /// The line of a prompt that came on the stream while no turn ran, as release 2.1.354 writes it.
    fn alone() -> Value {
        json!({
            "parentUuid": null, "isSidechain": false, "type": "user",
            "message": { "role": "user", "content": "count the apples" },
            "uuid": GIVEN, "timestamp": "2030-01-07T08:00:02.033Z",
            "promptSource": "sdk", "turnOrigin": "sdk", "sessionId": "s-1", "version": "2.1.354",
        })
    }

    /// The line of one that a running turn took in.
    fn within_a_turn() -> Value {
        json!({
            "parentUuid": "p-1", "isSidechain": false, "type": "attachment",
            "attachment": {
                "type": "queued_command", "prompt": "and the pears",
                "source_uuid": GIVEN, "delivery_id": "d-1", "commandMode": "prompt",
                "rowSource": "sdk", "timestamp": "2030-01-07T08:00:01.000Z", "hostsOwnTurn": false,
            },
            "uuid": OF_THE_LINE, "timestamp": "2030-01-07T08:00:02.033Z",
        })
    }

    #[test]
    fn a_prompt_of_the_stream_names_the_id_under_which_it_was_handed_over() {
        assert_eq!(of(&alone()).as_deref(), Some(GIVEN));
        assert_eq!(of(&within_a_turn()).as_deref(), Some(GIVEN));
    }

    /// The record of the harness beside it, that the prompt waited, names the id too. It is no item, so
    /// the prompt stands once in the conversation.
    #[test]
    fn the_record_that_a_prompt_waited_is_no_prompt_of_its_own() {
        let waited = json!({
            "type": "queue-operation", "operation": "enqueue", "content": "and the pears",
            "reason": "a-turn-runs", "commandUuid": GIVEN, "deliveryId": "d-1", "uuid": GIVEN,
        });
        assert_eq!(of(&waited), None);
        let read = crate::conversation::read(waited.to_string().as_bytes(), Whose::Session);
        assert_eq!(read, hive_adapter::Line::Passed);
    }

    #[test]
    fn a_line_that_names_who_gave_it_or_is_no_prompt_of_the_session_names_none() {
        for (what, line) in [
            ("a worker's", with(alone(), "/isSidechain", json!(true))),
            ("the harness's own", with(alone(), "/isMeta", json!(true))),
            (
                "of a mark that does not read",
                with(alone(), "/isMeta", json!("no")),
            ),
            ("a summary", with(alone(), "/isCompactSummary", json!(true))),
            (
                "a human's",
                with(alone(), "/origin", json!({ "kind": "human" })),
            ),
            (
                "a peer's",
                with(alone(), "/origin", json!({ "kind": "peer" })),
            ),
            ("an answer", with(alone(), "/type", json!("assistant"))),
            ("of a subtype", with(alone(), "/subtype", json!("a-form"))),
            ("with no id", with(alone(), "/uuid", json!(7))),
            ("with an empty id", with(alone(), "/uuid", json!(""))),
            (
                "a worker's, in a turn",
                with(within_a_turn(), "/isSidechain", json!(true)),
            ),
            (
                "a peer's, in a turn",
                with(
                    within_a_turn(),
                    "/attachment/origin",
                    json!({ "kind": "peer" }),
                ),
            ),
            (
                "with an id of its line alone",
                with(within_a_turn(), "/attachment/source_uuid", Value::Null),
            ),
            (
                "that does not hold the prompt",
                with(within_a_turn(), "/attachment/prompt", Value::Null),
            ),
            (
                "of another kind",
                with(within_a_turn(), "/attachment/type", json!("pasted_text")),
            ),
        ] {
            assert_eq!(of(&line), None, "{what}");
        }
        assert_eq!(handed(b"no JSON"), None);
        assert_eq!(handed(b"[]"), None);
    }
}
