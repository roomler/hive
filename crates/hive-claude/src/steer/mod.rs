//! What Hive writes on the standard input of a launched session of Claude Code, one JSON object to
//! a line, as `--input-format stream-json` takes it.
//!
//! The shapes are taken from the page "Agent SDK reference" of the documentation of Claude Code,
//! as the fake harness of the test kit takes them, until the recording of the live sitting
//! confirms them:
//!
//! | Line | What it is |
//! |---|---|
//! | `user`, a message of the role `user` whose content is the text, and `uuid` where Hive gives the prompt an id | a prompt: the brief, or a follow-up |
//! | `control_request` `interrupt`, under a `request_id` | an interrupt of the turn, which the session answers under the same `request_id` |
//!
//! The answer to a permission or a question that the session asked for joins this module with the
//! steer (B32's fourth part).

use hive_core::id::ExternalId;
use serde_json::json;

/// The subtype of the request to interrupt the turn.
pub const INTERRUPT: &str = "interrupt";

/// The line of a prompt to the session, without its line feed: the text, and the id that Hive
/// gave the prompt, where it gave one, which the session reports again for the turn that the
/// prompt starts.
pub fn prompt(text: &str, id: Option<&ExternalId>) -> String {
    let mut line = json!({
        "type": "user",
        "message": { "role": "user", "content": text },
        "parent_tool_use_id": null,
    });
    if let Some(id) = id {
        line["uuid"] = json!(id.reported());
    }
    line.to_string()
}

/// The line of a request to interrupt the turn, without its line feed, under this id of the
/// request.
pub fn interrupt(request: &str) -> String {
    json!({
        "type": "control_request",
        "request_id": request,
        "request": { "subtype": INTERRUPT },
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn read(line: &str) -> Value {
        assert!(!line.contains('\n'), "a line holds no line feed: {line:?}");
        serde_json::from_str(line).unwrap_or_else(|error| panic!("{line:?}: {error}"))
    }

    /// A prompt is one line of the role `user` whose content is the text as it is, with its line
    /// feeds and quotes, and its id where Hive gave it one.
    #[test]
    fn a_prompt_is_one_line_of_the_user_with_its_id_where_it_has_one() {
        let text = "Review the change.\nThen say \"done\".";
        let plain = read(&prompt(text, None));
        assert_eq!(plain["type"], "user");
        assert_eq!(plain["message"]["role"], "user");
        assert_eq!(plain["message"]["content"], text);
        assert_eq!(plain.get("uuid"), None);
        let id = ExternalId::from_reported("1b4e28ba-2fa1-41d2-883f-0016d3cca427")
            .unwrap_or_else(|error| panic!("{error:?}"));
        let named = read(&prompt(text, Some(&id)));
        assert_eq!(named["uuid"], "1b4e28ba-2fa1-41d2-883f-0016d3cca427");
        assert_eq!(named["message"], plain["message"]);
    }

    /// An interrupt is a control request of the subtype `interrupt` under the id given.
    #[test]
    fn an_interrupt_is_a_control_request_under_its_id() {
        let line = read(&interrupt("interrupt-7"));
        assert_eq!(line["type"], "control_request");
        assert_eq!(line["request_id"], "interrupt-7");
        assert_eq!(line["request"]["subtype"], INTERRUPT);
    }
}
