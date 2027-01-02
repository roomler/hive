//! What a headless session of Claude Code takes on its standard input, what it answers there at
//! once, and what it refuses.
//!
//! With `--input-format stream-json`, Hive writes one JSON object to a line on the standard input
//! of the session. The shapes are taken from the page "Agent SDK reference" of the documentation
//! of Claude Code, until the recording of the live sitting replaces them, scrubbed. The session
//! reads these lines:
//!
//! - `user`, a message of the role `user` whose content is a text, or a list of blocks of which
//!   at least one is a text: it takes the text as a prompt, the follow-up that the session waits
//!   for.
//! - `control_request` `interrupt`, with a `request_id`: it takes it as an interrupt, and answers
//!   at once with a `control_response` `success` under the same `request_id`.
//! - `control_request` of another subtype, with a `request_id`: it answers at once with a
//!   `control_response` `error` under the same `request_id`, and takes nothing.
//! - `control_response`, `success` or `error`, under the `request_id` of a request that the
//!   session wrote and that no answer has come to yet. A `success` holds a `behavior`, `allow` or
//!   `deny`, and an `error` its text. A `success` to a permission is taken as the answer to it,
//!   under the `tool_use_id` of its call ([`Came::Answered`]): the step that waits for it says it
//!   as the harness's decision, and where no step waits for it, as where the plan of the scenario
//!   places the decision (the doc of [`crate::fake::script::Step::Permission`]), it is kept and
//!   changes nothing. A `success` to a question, and an `error`, are taken as nothing. The
//!   answer closes its request either way. With `--replay-user-messages` the session writes a `success`
//!   back on its standard output at once, as it came, under the `request_id` of its own request. Claude
//!   Code 2.1.354 was seen to write a yes back. What it does with a no, with an `error` and without the flag
//!   was not seen: the session writes a no back, and neither of the others. A request stays open here after
//!   an interrupt, so a yes that comes after that is written back too, where Claude Code wrote no line.
//! - a stop or the end of the workers in the kit's own form ([`crate::fake::native`]): it takes
//!   it, as the dialect of Claude Code does. The kit stops a session and ends its workers so. A
//!   follow-up or an interrupt of the kit's own form is refused: Hive writes them in the stream.
//!
//! It refuses every other line, and says why ([`refuses`]): one that is no JSON object, of a type
//! that the stream does not have, a user message without a text, a request without its id, an
//! answer to no open request or of a shape that the vendor's page does not give. The program ends
//! the session with 1 then, and names the line. A launch that writes a line that Claude Code
//! cannot read fails against the fake harness, and does not wait on a session that would never
//! answer.
//!
//! Every line is in the journal of the process, whatever the session takes of it.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use serde_json::{Map, Value, json};

use super::super::Claude;
use crate::fake::dialect::Dialect;
use crate::fake::engine::Came;
use crate::fake::script::Decision;

/// The subtype of the request to interrupt the turn.
pub const INTERRUPT: &str = "interrupt";

/// The requests that the session wrote and that no answer has come to yet: the `request_id` of
/// each, with the `tool_use_id` of the call where it asks for a permission, and `None` where it
/// asks a question.
pub type Open = Mutex<BTreeMap<String, Option<String>>>;

/// A prompt that came under an id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Prompt {
    /// Its text.
    pub text: String,
    /// The `uuid` of its line.
    pub id: String,
}

/// The prompt of a line `user` that names a `uuid`, or `None`.
pub fn under_an_id(line: &[u8]) -> Option<Prompt> {
    let object = object(line)?;
    let id = object.get("uuid")?.as_str()?.to_owned();
    let text = (object.get("type")? == "user").then(|| prompt(&object))?;
    Some(Prompt {
        text: text.ok()?,
        id,
    })
}

/// What the session takes of one line on its standard input, or `None`. A line that [`refuses`]
/// refuses is taken as nothing. An answer that it takes closes the request that it answers in
/// `open`.
pub fn takes(line: &[u8], open: &Open) -> Option<Came> {
    let object = object(line)?;
    match object.get("type").and_then(Value::as_str) {
        Some("user") => prompt(&object).ok().map(Came::FollowUp),
        Some("control_request") => {
            request(&object).ok()?;
            (subtype(&object) == Some(INTERRUPT)).then_some(Came::Interrupt)
        }
        Some("control_response") => {
            let (request, verdict) = answer(&object, open).ok()?;
            let call = open
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&request)
                .flatten();
            Some(Came::Answered {
                id: call?,
                verdict: verdict?,
            })
        }
        Some(_) => None,
        None => kits(line),
    }
}

/// Why the session refuses one line on its standard input, or `None` for a line that it reads. An
/// answer is read only to a request in `open`, which it leaves open: [`takes`] closes it.
pub fn refuses(line: &[u8], open: &Open) -> Option<String> {
    let Some(object) = object(line) else {
        return Some("it is no JSON object".into());
    };
    match object.get("type") {
        Some(Value::String(kind)) if kind == "user" => prompt(&object).err(),
        Some(Value::String(kind)) if kind == "control_request" => request(&object).err(),
        Some(Value::String(kind)) if kind == "control_response" => answer(&object, open).err(),
        Some(Value::String(kind)) => Some(format!(
            "the stream of input has no line of the type `{kind}`"
        )),
        Some(_) => Some("its `type` is no text".into()),
        None if kits(line).is_some() => None,
        None => Some(
            "it has no `type`, and is no stop or end of the workers of the kit's own form".into(),
        ),
    }
}

/// The line that the session writes at once on its standard output for one line on its standard
/// input, with its line feed, or `None`: the answer to a request and, where the session was started to
/// `replay`, a `success` to a request in `open` as it came. It leaves that request open, as [`refuses`] does.
pub fn replies(line: &[u8], open: &Open, replay: bool) -> Option<Vec<u8>> {
    let object = object(line)?;
    match object.get("type").and_then(Value::as_str) {
        Some("control_request") => request(&object).ok()?,
        Some("control_response") if replay => {
            let (_, verdict) = answer(&object, open).ok()?;
            verdict?;
            return Some([line.trim_ascii(), b"\n"].concat());
        }
        _ => return None,
    }
    let id = request_id(&object)?;
    let response = match subtype(&object) {
        Some(INTERRUPT) => json!({ "subtype": "success", "request_id": id, "response": {} }),
        other => json!({
            "subtype": "error",
            "request_id": id,
            "error": format!(
                "the fake harness answers no request of the subtype {}",
                other.unwrap_or("that is not given")
            ),
        }),
    };
    let reply = json!({ "type": "control_response", "response": response });
    Some(format!("{reply}\n").into_bytes())
}

/// The line as a JSON object, or `None`.
fn object(line: &[u8]) -> Option<Map<String, Value>> {
    match serde_json::from_slice(line.trim_ascii()) {
        Ok(Value::Object(object)) => Some(object),
        _ => None,
    }
}

/// A line of the kit's own form that the stream takes: a stop or the end of the workers.
fn kits(line: &[u8]) -> Option<Came> {
    match Claude.takes(line) {
        Some(came @ (Came::Stop | Came::WorkersEnded)) => Some(came),
        _ => None,
    }
}

/// The `request_id` of a request, where it is a text.
fn request_id(object: &Map<String, Value>) -> Option<&str> {
    object.get("request_id").and_then(Value::as_str)
}

/// The subtype of a request.
fn subtype(object: &Map<String, Value>) -> Option<&str> {
    object
        .get("request")
        .and_then(|request| request.get("subtype"))
        .and_then(Value::as_str)
}

/// A request of Hive to the session, or why it is none: it has its id and its request. A request
/// of a subtype that the session does not know is read, and answered with an error.
fn request(object: &Map<String, Value>) -> Result<(), String> {
    if request_id(object).is_none_or(str::is_empty) {
        return Err("a `control_request` without its `request_id`".into());
    }
    if !object.get("request").is_some_and(Value::is_object) {
        return Err("a `control_request` without its `request`".into());
    }
    Ok(())
}

/// An answer of Hive to a request of the session in `open`, or why it is none: the `request_id`
/// of the request, with the decision of a `success` and `None` for an `error`.
fn answer(object: &Map<String, Value>, open: &Open) -> Result<(String, Option<Decision>), String> {
    let Some(response) = object.get("response").and_then(Value::as_object) else {
        return Err("a `control_response` without its `response`".into());
    };
    let Some(id) = response.get("request_id").and_then(Value::as_str) else {
        return Err("a `control_response` without the `request_id` of the request".into());
    };
    let verdict = match response.get("subtype").and_then(Value::as_str) {
        Some("success") => {
            let behavior = response
                .get("response")
                .and_then(|decided| decided.get("behavior"))
                .and_then(Value::as_str);
            match behavior {
                Some("allow") => Some(Decision::Allow),
                Some("deny") => Some(Decision::Deny),
                _ => {
                    return Err(format!(
                        "a `control_response` `success` to `{id}` whose `behavior` is not \
                         `allow` or `deny`"
                    ));
                }
            }
        }
        Some("error") => {
            if !response.get("error").is_some_and(Value::is_string) {
                return Err(format!(
                    "a `control_response` `error` to `{id}` without its `error`"
                ));
            }
            None
        }
        _ => {
            return Err(format!(
                "a `control_response` to `{id}` whose `subtype` is not `success` or `error`"
            ));
        }
    };
    if !open
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains_key(id)
    {
        return Err(format!(
            "a `control_response` to `{id}`, which is no request of the session that waits for \
             its answer"
        ));
    }
    Ok((id.to_owned(), verdict))
}

/// The text of a user message: its content where that is a text, or its blocks of text, each on a
/// line of its own. A message of another role, or one without text, is no prompt, and the error
/// says why.
fn prompt(object: &Map<String, Value>) -> Result<String, String> {
    let Some(message) = object.get("message").and_then(Value::as_object) else {
        return Err("a `user` line without its `message`".into());
    };
    match message.get("role").and_then(Value::as_str) {
        Some("user") => {}
        Some(role) => return Err(format!("a `user` line of the role `{role}`")),
        None => return Err("a `user` line without its `role`".into()),
    }
    let text = match message.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|block| block.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return Err("a `user` line whose `content` is no text or list of blocks".into()),
    };
    if text.is_empty() {
        return Err("a `user` line without a text".into());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::native;

    /// A request of this subtype under the id `req-1`.
    fn request(subtype: &str) -> Vec<u8> {
        json!({
            "type": "control_request",
            "request_id": "req-1",
            "request": { "subtype": subtype },
        })
        .to_string()
        .into_bytes()
    }

    /// A user message of this content.
    fn user(role: &str, content: Value) -> Vec<u8> {
        json!({ "type": "user", "message": { "role": role, "content": content } })
            .to_string()
            .into_bytes()
    }

    /// An answer of this subtype and body to the request `id`.
    fn answer(id: &str, subtype: &str, body: (&str, Value)) -> Vec<u8> {
        let mut response = json!({ "subtype": subtype, "request_id": id });
        response[body.0] = body.1;
        json!({ "type": "control_response", "response": response })
            .to_string()
            .into_bytes()
    }

    /// No request open.
    fn none_open() -> Open {
        Mutex::default()
    }

    /// The line that answers `line`, read as JSON.
    fn reply(line: &[u8]) -> Value {
        let bytes = replies(line, &none_open(), true)
            .unwrap_or_else(|| panic!("{} is answered by no line", String::from_utf8_lossy(line)));
        let text = String::from_utf8(bytes).expect("an answer is text");
        let one = text
            .strip_suffix('\n')
            .filter(|one| !one.contains('\n'))
            .unwrap_or_else(|| panic!("{text:?} is not one line with its line feed"));
        serde_json::from_str(one).expect("an answer is JSON")
    }

    /// Holds that `line` is refused, for a reason that holds `says`, and is taken as nothing and
    /// answered by no line.
    fn refused(line: &[u8], open: &Open, says: &str) {
        let shown = String::from_utf8_lossy(line);
        let why = refuses(line, open).unwrap_or_else(|| {
            panic!(
                "{shown} is read: look at refuses in crates/hive-testkit/src/fake/claude/stream/input.rs"
            )
        });
        assert!(
            why.contains(says),
            "{shown} is refused as {why:?}, which does not say {says:?}"
        );
        assert_eq!(
            (takes(line, open), replies(line, open, true)),
            (None, None),
            "{shown} is taken or answered"
        );
    }

    #[test]
    fn a_user_message_is_a_follow_up_and_its_text_is_the_prompt() {
        let blocks = json!([
            { "type": "text", "text": "Add the tests." },
            { "type": "image", "source": {} },
            { "type": "text", "text": "Then run them." },
        ]);
        for (line, came) in [
            (user("user", json!("Add the tests.")), "Add the tests."),
            (user("user", blocks), "Add the tests.\nThen run them."),
        ] {
            assert_eq!(
                (refuses(&line, &none_open()), takes(&line, &none_open())),
                (None, Some(Came::FollowUp(came.into()))),
                "{} is taken otherwise: look at prompt in crates/hive-testkit/src/fake/claude/stream/input.rs",
                String::from_utf8_lossy(&line)
            );
        }
    }

    #[test]
    fn a_user_message_without_a_text_or_of_another_role_is_refused() {
        let open = none_open();
        let image = json!([{ "type": "image", "source": {} }]);
        for (line, says) in [
            (
                user("assistant", json!("Add the tests.")),
                "the role `assistant`",
            ),
            (user("user", json!("")), "without a text"),
            (user("user", image), "without a text"),
            (user("user", json!(7)), "no text or list of blocks"),
            (br#"{"type":"user"}"#.to_vec(), "without its `message`"),
            (
                br#"{"type":"user","message":{"content":"Go on."}}"#.to_vec(),
                "without its `role`",
            ),
        ] {
            refused(&line, &open, says);
        }
    }

    #[test]
    fn an_interrupt_is_taken_and_answered_at_once_under_its_id() {
        let line = request(INTERRUPT);
        assert_eq!(refuses(&line, &none_open()), None);
        assert_eq!(takes(&line, &none_open()), Some(Came::Interrupt));
        assert_eq!(
            reply(&line),
            json!({
                "type": "control_response",
                "response": { "subtype": "success", "request_id": "req-1", "response": {} },
            }),
            "the interrupt is answered otherwise: look at replies in crates/hive-testkit/src/fake/claude/stream/input.rs"
        );
    }

    #[test]
    fn a_request_without_its_id_or_its_request_is_refused() {
        let open = none_open();
        for (line, says) in [
            (
                json!({ "type": "control_request", "request": { "subtype": INTERRUPT } }),
                "without its `request_id`",
            ),
            (
                json!({ "type": "control_request", "request_id": "", "request": { "subtype": INTERRUPT } }),
                "without its `request_id`",
            ),
            (
                json!({ "type": "control_request", "request_id": "req-1" }),
                "without its `request`",
            ),
        ] {
            let line = line.to_string().into_bytes();
            refused(&line, &open, says);
        }
    }

    #[test]
    fn another_request_is_answered_with_an_error_and_taken_as_nothing() {
        let line = request("set_model");
        assert_eq!(
            (refuses(&line, &none_open()), takes(&line, &none_open())),
            (None, None)
        );
        let answer = reply(&line);
        assert_eq!(
            (
                answer["type"].as_str(),
                answer["response"]["subtype"].as_str(),
                answer["response"]["request_id"].as_str(),
            ),
            (Some("control_response"), Some("error"), Some("req-1"))
        );
        assert!(
            answer["response"]["error"]
                .as_str()
                .is_some_and(|error| error.contains("set_model")),
            "the error does not name the subtype: {answer}"
        );
    }

    /// A `success` comes back as it came, where the session was started to replay, and an `error` never does.
    #[test]
    fn an_answer_to_a_permission_is_taken_under_its_call_once_and_another_answer_as_nothing() {
        let open = Mutex::new(BTreeMap::from([
            ("req-2".to_owned(), Some("toolu_1".to_owned())),
            ("req-3".to_owned(), Some("toolu_2".to_owned())),
            ("req-4".to_owned(), None),
            ("req-5".to_owned(), Some("toolu_3".to_owned())),
        ]));
        let allowed = answer(
            "req-2",
            "success",
            (
                "response",
                json!({ "behavior": "allow", "updatedInput": {} }),
            ),
        );
        let denied = answer(
            "req-3",
            "success",
            (
                "response",
                json!({ "behavior": "deny", "message": "Not on the main branch." }),
            ),
        );
        let to_question = answer(
            "req-4",
            "success",
            (
                "response",
                json!({ "behavior": "allow", "updatedInput": {} }),
            ),
        );
        let failed = answer("req-5", "error", ("error", json!("Hive stopped.")));
        let answered = |id: &str, verdict| {
            Some(Came::Answered {
                id: id.to_owned(),
                verdict,
            })
        };
        for (line, came, comes_back) in [
            (&allowed, answered("toolu_1", Decision::Allow), true),
            (&denied, answered("toolu_2", Decision::Deny), true),
            (&to_question, None, true),
            (&failed, None, false),
        ] {
            let shown = String::from_utf8_lossy(line);
            let with_its_end = |end: &[u8]| [line.as_slice(), end].concat();
            for (end, replay) in [("", true), ("\n", true), ("\r\n", true), ("\n", false)] {
                assert_eq!(
                    replies(&with_its_end(end.as_bytes()), &open, replay),
                    (comes_back && replay).then(|| with_its_end(b"\n")),
                    "{shown} comes back otherwise, {replay}: look at replies in crates/hive-testkit/src/fake/claude/stream/input.rs"
                );
            }
            assert_eq!(
                (refuses(line, &open), takes(line, &open)),
                (None, came),
                "{shown} is not taken as its answer: look at takes in crates/hive-testkit/src/fake/claude/stream/input.rs"
            );
        }
        assert!(
            open.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_empty(),
            "an answer left its request open"
        );
        refused(&allowed, &open, "no request of the session");
    }

    #[test]
    fn an_answer_to_no_open_request_or_of_another_shape_is_refused() {
        let open = Mutex::new(BTreeMap::from([(
            "req-2".to_owned(),
            Some("toolu_1".to_owned()),
        )]));
        let allow = (
            "response",
            json!({ "behavior": "allow", "updatedInput": {} }),
        );
        for (line, says) in [
            (
                answer("req-9", "success", allow.clone()),
                "no request of the session",
            ),
            (
                answer(
                    "req-2",
                    "success",
                    ("response", json!({ "behavior": "maybe" })),
                ),
                "`allow` or `deny`",
            ),
            (
                answer("req-2", "success", ("other", json!(1))),
                "`allow` or `deny`",
            ),
            (
                answer("req-2", "error", ("other", json!(1))),
                "without its `error`",
            ),
            (
                answer("req-2", "done", allow.clone()),
                "`success` or `error`",
            ),
            (
                br#"{"type":"control_response"}"#.to_vec(),
                "without its `response`",
            ),
            (
                br#"{"type":"control_response","response":{"subtype":"success"}}"#.to_vec(),
                "without the `request_id`",
            ),
        ] {
            refused(&line, &open, says);
        }
        assert_eq!(
            open.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .keys()
                .collect::<Vec<_>>(),
            ["req-2"],
            "a refused answer closed its request"
        );
    }

    #[test]
    fn a_line_that_is_no_json_object_or_of_another_type_is_refused() {
        let open = none_open();
        for (line, says) in [
            (&b"not json"[..], "no JSON object"),
            (b"[1, 2]", "no JSON object"),
            (br#"{"type":"usr","message":{}}"#, "the type `usr`"),
            (br#"{"type":7}"#, "no text"),
            (br#"{"stop":false}"#, "no `type`"),
        ] {
            refused(line, &open, says);
        }
    }

    #[test]
    fn a_stop_or_the_end_of_the_workers_of_the_kits_own_form_is_taken_and_no_other() {
        let open = none_open();
        for came in [Came::Stop, Came::WorkersEnded] {
            let line = native::input_of(&came);
            assert_eq!(
                (
                    refuses(line.as_bytes(), &open),
                    takes(line.as_bytes(), &open),
                    replies(line.as_bytes(), &open, true)
                ),
                (None, Some(came), None),
                "a line of the kit's own form is no longer taken: look at kits in crates/hive-testkit/src/fake/claude/stream/input.rs"
            );
        }
        for came in [Came::FollowUp("Go on.".into()), Came::Interrupt] {
            let line = native::input_of(&came);
            refused(line.as_bytes(), &open, "no `type`");
        }
    }
}
