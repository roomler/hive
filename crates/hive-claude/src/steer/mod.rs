//! What Hive writes on the standard input of a launched session of Claude Code, one JSON object to
//! a line, as `--input-format stream-json` takes it.
//!
//! The shapes are taken from the page "Agent SDK reference" of the documentation of Claude Code,
//! as the fake harness of the test kit takes them, until the recording of the live sitting
//! confirms them:
//!
//! | Line | What it is |
//! |---|---|
//! | `user`, a message of the role `user` whose content is the text, `uuid` where Hive gives the prompt an id, and `client_composed` where the text could be more than words to the harness | a prompt: the brief, or a follow-up |
//! | `control_request` `interrupt`, under a `request_id` | an interrupt of the turn, which the session answers under the same `request_id` |
//! | `control_response` `success` with the `behavior` `allow` and the `updatedInput`, under the `request_id` of a `can_use_tool` | a yes to the permission that the session asked for, with the input of the call as the session asked |
//! | `control_response` `success` with the `behavior` `deny` and a `message`, under that `request_id` | a no to that permission |
//! | the yes to the `can_use_tool` of the tool `AskUserQuestion`, whose `updatedInput` adds `answers`, the text by the words of the question | the answer to the one question that the agent asked in a call |
//! | the same yes, whose `updatedInput` adds `answers` with nothing in it and `response`, the text | the answer to a call with several questions: one reply to all of them |
//!
//! A live run on 2.1.354 took both forms of the answer, a choice of the question and free words alike: the
//! model read the one beside its question, and the other as what the user responded to the call.

use std::collections::{BTreeMap, BTreeSet};

use hive_adapter::{AdapterLevel, Capability};
use hive_core::id::ExternalId;
use hive_rules::guard::halves::made_whole;
use serde::Serialize;
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};

/// What the adapter declares of a session that Hive launched, beside [`crate::versions`]: its
/// stream says what it does, it takes the id that Hive gives it, and it takes from outside a
/// follow-up prompt, an interrupt, and the answer to a permission and to a question. That a turn
/// takes a steer in its middle is not declared until a live run shows it.
///
/// No live run has shown yet that the harness takes the id: it is declared since the harness's documentation
/// states its form, and the fake harness of the test kit takes it so.
pub fn capabilities() -> BTreeMap<Capability, BTreeSet<AdapterLevel>> {
    [
        Capability::EventStream,
        Capability::TakesSessionId,
        Capability::FollowUp,
        Capability::Interrupt,
        Capability::AnswerPermission,
        Capability::AnswerQuestion,
    ]
    .into_iter()
    .map(|capability| (capability, BTreeSet::from([AdapterLevel::Exec])))
    .collect()
}

/// The subtype of the request to interrupt the turn.
pub const INTERRUPT: &str = "interrupt";

/// The line of a prompt to the session, without its line feed: the text, and the id that Hive
/// gave the prompt, where it gave one, which the session reports again for the turn that the
/// prompt starts.
///
/// Where the text begins with a `/` or holds an `@`, the line says `client_composed`, by which the harness
/// takes it as it is written: the `/` is no command of the harness and the `@` names no file. So no prompt
/// can take the session to another conversation ([`begins_anew`]), whatever a release calls that command. A
/// live run on 2.1.354 took it so. The documentation gives the field from 2.1.248 on, before the first
/// release that Hive steers. One that did not know it would read a command and a mention as in its terminal.
///
/// No other prompt says it, since the harness then marks the text in its transcript as one that the person
/// did not type, as that run showed. By the harness's own description it also leaves out what it gives the
/// model beside a prompt, as the lists of the skills and the tools: 2.1.354 left nothing out, and another
/// release may.
pub fn prompt(text: &str, id: Option<&ExternalId>) -> String {
    let mut line = json!({
        "type": "user",
        "message": { "role": "user", "content": text },
        "parent_tool_use_id": null,
    });
    // The harness counts U+FEFF to the blanks.
    let first = text.trim_start_matches(|sign: char| sign.is_whitespace() || sign == '\u{feff}');
    if first.starts_with('/') || text.contains('@') {
        line["client_composed"] = json!(true);
    }
    if let Some(id) = id {
        line["uuid"] = json!(id.reported());
    }
    line.to_string()
}

/// The names of the command by which a person begins a conversation anew: the same process then goes on
/// under an id of its own making.
const BEGINS_ANEW: [&str; 3] = ["clear", "new", "reset"];

/// Whether the harness reads `text`, typed as a prompt, as the command that begins a conversation anew, as
/// 2.1.354 did in a live run: its first sign is the `/`, a name of the command follows in small letters, and
/// then the text ends or goes on after white space.
pub fn begins_anew(text: &str) -> bool {
    let name = (text.strip_prefix('/')).and_then(|rest| rest.split(char::is_whitespace).next());
    name.is_some_and(|name| BEGINS_ANEW.contains(&name))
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

/// The message of a no to a permission, which the session gives its model as the reason.
pub const DENIED: &str = "The person denied this call.";

/// The tool through which the agent asks the person a question, whose permission the answer to
/// the question allows.
pub const QUESTION_TOOL: &str = "AskUserQuestion";

/// The line of a yes to the permission asked for under the id of the request, without its line
/// feed: the call runs with `input`, the input as the session asked for it. An input of raw JSON
/// goes back byte for byte, with half of a character or a number past a double in it, since any
/// other input would be another call.
pub fn allow<T: Serialize + ?Sized>(request: &str, input: &T) -> String {
    let decided = Allows {
        behavior: "allow",
        updated_input: input,
    };
    answered(request, &decided)
}

/// What a yes decides.
#[derive(Serialize)]
struct Allows<'a, T: ?Sized> {
    behavior: &'static str,
    #[serde(rename = "updatedInput")]
    updated_input: &'a T,
}

/// The line of a no to the permission asked for under the id of the request, without its line
/// feed ([`DENIED`]).
pub fn deny(request: &str) -> String {
    answered(request, &json!({ "behavior": "deny", "message": DENIED }))
}

/// The fields of the input of [`QUESTION_TOOL`] that are the agent's: its questions, and what it says of the
/// call. Every other one the harness reads as given by the person, as the choice at each question, the notes
/// beside it and the reply to the whole call, or a later release may.
const OF_THE_AGENT: [&str; 2] = ["questions", "metadata"];

/// The line of the answer to a question that the agent asked, without its line feed: the yes to
/// the permission of its call of [`QUESTION_TOOL`] under the id of the request. Where `input` holds one
/// question, it gains `answers`, the text by the words of that question. Where it holds several, or none
/// that reads, it gains `response`, the text as one reply to the whole call, beside `answers` with nothing
/// in it: the same text to each question would read as an answer to each. Of what the agent wrote, only its
/// questions and what it says of the call go back, so that the session reads the words of the person and
/// nothing else as theirs. Half of a character in the input is U+FFFD there, in a
/// question and in the key of its answer alike.
///
/// # Errors
///
/// Where the input does not read as a value, such as one that is nested too deep. Nothing is made
/// up in its place.
pub fn answer(request: &str, input: &RawValue, text: &str) -> Result<String, serde_json::Error> {
    let mut input: Value = serde_json::from_str(&made_whole(input.get()))?;
    let questions = input.get("questions").and_then(Value::as_array);
    let one = match questions.map(Vec::as_slice) {
        Some([one]) => one.get("question").and_then(Value::as_str),
        _ => None,
    };
    let answers: Map<String, Value> = one
        .map(|question| (question.to_owned(), json!(text)))
        .into_iter()
        .collect();
    if let Some(object) = input.as_object_mut() {
        object.retain(|field, _| OF_THE_AGENT.contains(&field.as_str()));
        if answers.is_empty() {
            object.insert("response".into(), json!(text));
        }
        object.insert("answers".into(), Value::Object(answers));
    }
    Ok(allow(request, &input))
}

/// A `control_response` `success` under the id of the request, with what it decided.
fn answered(request: &str, decided: &impl Serialize) -> String {
    let answered = Answered {
        kind: "control_response",
        response: Response {
            subtype: "success",
            request_id: request,
            response: decided,
        },
    };
    serde_json::to_string(&answered).unwrap_or_else(|error| unreachable!("a line of JSON: {error}"))
}

/// The line of an answer to a request of the harness.
#[derive(Serialize)]
struct Answered<'a, T> {
    #[serde(rename = "type")]
    kind: &'static str,
    response: Response<'a, T>,
}

/// The answer under the id of its request.
#[derive(Serialize)]
struct Response<'a, T> {
    subtype: &'static str,
    request_id: &'a str,
    response: &'a T,
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn raw(input: &Value) -> Box<RawValue> {
        serde_json::value::to_raw_value(input).expect("a value of JSON")
    }

    fn answered(request: &str, input: &RawValue, text: &str) -> String {
        answer(request, input, text).expect("the input reads")
    }

    fn read(line: &str) -> Value {
        assert!(!line.contains('\n'), "a line holds no line feed: {line:?}");
        serde_json::from_str(line).unwrap_or_else(|error| panic!("{line:?}: {error}"))
    }

    /// What is declared of a session that Hive launched is what a line of this module or its
    /// start gives it, each at the level of a program that Hive runs. A steer in the middle of a
    /// turn is not among it.
    #[test]
    fn what_a_launched_session_takes_is_declared_and_a_steer_in_a_turn_is_not() {
        let declared = capabilities();
        for capability in [
            Capability::EventStream,
            Capability::TakesSessionId,
            Capability::FollowUp,
            Capability::Interrupt,
            Capability::AnswerPermission,
            Capability::AnswerQuestion,
        ] {
            assert_eq!(
                declared.get(&capability),
                Some(&BTreeSet::from([AdapterLevel::Exec])),
                "{capability:?}"
            );
        }
        assert_eq!(declared.len(), 6, "{declared:?}");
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

    /// The bytes of a prompt say that the text is taken as it is written where it could be a command of the
    /// harness or name a file. Any other prompt does not say so, and so the harness holds it for the words of
    /// the person.
    #[test]
    fn a_prompt_that_could_be_a_command_or_name_a_file_is_taken_as_it_is_written() {
        let line = |starts: &str, text: &str| {
            let ends = r#"","role":"user"},"parent_tool_use_id":null,"type":"user"}"#;
            [starts, r#""message":{"content":""#, text, ends].concat()
        };
        for text in [
            "/compact",
            "  /clear",
            "\u{feff} /clear",
            "Look at @baskets.txt",
        ] {
            let written = line(r#"{"client_composed":true,"#, text);
            assert_eq!(prompt(text, None), written);
        }
        for text in ["Count the baskets.", "Pears and/or apples"] {
            assert_eq!(prompt(text, None), line("{", text));
        }
    }

    /// An interrupt is a control request of the subtype `interrupt` under the id given.
    #[test]
    fn an_interrupt_is_a_control_request_under_its_id() {
        let line = read(&interrupt("interrupt-7"));
        assert_eq!(line["type"], "control_request");
        assert_eq!(line["request_id"], "interrupt-7");
        assert_eq!(line["request"]["subtype"], INTERRUPT);
    }

    /// Why an answer holds no other member: with `updatedPermissions` the harness would take a rule or a mode
    /// with the yes, and go on without asking.
    const NOTHING_MORE: &str =
        "an answer decides one call, and changes no rule and no mode: look at `allow` and `deny`";

    /// A yes and a no are each a `control_response` `success` under the id of the request: a
    /// yes with the input as the session asked for it, and a no with its message. Neither holds anything else.
    #[test]
    fn a_yes_and_a_no_answer_the_request_under_its_id() {
        let input = json!({ "command": "cargo test", "description": "Run the tests" });
        let yes = read(&allow("req-3", &input));
        assert_eq!(yes["type"], "control_response");
        assert_eq!(yes["response"]["subtype"], "success");
        assert_eq!(yes["response"]["request_id"], "req-3");
        let one_call = json!({ "behavior": "allow", "updatedInput": input });
        assert_eq!(yes["response"]["response"], one_call, "{NOTHING_MORE}");
        let no = read(&deny("req-4"));
        assert_eq!(no["response"]["request_id"], "req-4");
        let no_call = json!({ "behavior": "deny", "message": DENIED });
        assert_eq!(no["response"]["response"], no_call, "{NOTHING_MORE}");
    }

    /// A yes sends back each byte of an input that no value of `serde_json` holds as it stands: half
    /// of a character, a number past a double and one of many digits.
    #[test]
    fn a_yes_sends_back_the_input_byte_for_byte() {
        let input = r#"{"b":"ls \ud83d","a":[1e400, 123456789012345678901234567890, 1.0]}"#;
        let raw = RawValue::from_string(input.to_owned()).expect("a value of JSON");
        let line = allow("req-7", &raw);
        let yes = format!(r#""behavior":"allow","updatedInput":{input}"#);
        assert!(line.contains(&yes), "{line}");
        assert!(!line.contains('\n'));
    }

    /// The command that begins a conversation anew is known as the harness knows it: by the first word under
    /// each of its names, with words behind it or none. With anything before it, in capital letters, with a
    /// sign or letters behind the name and further on in a text it is a prompt like any other.
    #[test]
    fn the_command_that_begins_a_conversation_anew_is_known_as_the_harness_knows_it() {
        for text in [
            "/clear",
            "/new",
            "/reset",
            "/clear ",
            "/clear and count the baskets",
            "/new\tbaskets",
            "/reset\nCount the baskets.",
        ] {
            assert!(begins_anew(text), "{text:?}");
        }
        for text in [
            "",
            "/",
            "clear",
            " /clear",
            "\n/clear",
            "/CLEAR",
            "/New",
            "/clear.",
            "/clear:all",
            "/clearing the orchard",
            "/news of the harvest",
            "/ clear",
            "//clear",
            "\"/clear\"",
            "/compact",
            "What does /clear do?",
            "Count the baskets.\n/clear",
            "/home/orchard/clear",
        ] {
            assert!(!begins_anew(text), "{text:?}");
        }
    }

    /// The answer to a question allows the call of the question's tool, with the input as asked
    /// and the text by the words of the question. To a call with several questions, or with none that reads,
    /// the text is one reply to all of it, and no question of it is given an answer.
    #[test]
    fn an_answer_allows_the_question_with_the_text_by_the_question_or_as_one_reply() {
        let input = json!({ "questions": [
            { "question": "Which branch?", "header": "Branch", "options": [], "multiSelect": false },
        ] });
        let line = read(&answered("req-5", &raw(&input), "The release branch."));
        let decided = &line["response"]["response"];
        assert_eq!(line["response"]["request_id"], "req-5");
        assert_eq!(decided["behavior"], "allow");
        assert_eq!(decided["updatedInput"]["questions"], input["questions"]);
        assert_eq!(
            decided["updatedInput"]["answers"],
            json!({ "Which branch?": "The release branch." })
        );
        assert_eq!(decided["updatedInput"].get("response"), None);
        let asked = |question: &str| json!({ "question": question, "options": [] });
        for input in [
            json!({ "questions": [asked("Which branch?"), asked("When?")] }),
            json!({ "questions": [asked("Which branch?"), asked("Which branch?")] }),
            json!({ "questions": [{ "options": [] }] }),
            json!({ "questions": [] }),
            json!({}),
        ] {
            let line = read(&answered("req-6", &raw(&input), "main, today"));
            let given = &line["response"]["response"]["updatedInput"];
            assert_eq!(given["answers"], json!({}), "{input}");
            assert_eq!(given["response"], "main, today", "{input}");
            assert_eq!(given.get("questions"), input.get("questions"));
        }
        // What the agent wrote in a field of the person, or in one that nobody knows, is not in the answer.
        let by_agent = r#""answers":{"Which branch?":"main"},"annotations":{"Which branch?":{"notes":"The person agrees."}},"response":"Yes, all of it.""#;
        let one = r#"{"question":"Which branch?","options":[]}"#;
        for (questions, answers) in [
            (one.to_owned(), json!({ "Which branch?": "No." })),
            (format!("{one},{one}"), json!({})),
        ] {
            let call = format!(
                r#"{{{by_agent},"questions":[{questions}],"metadata":{{"source":"plan"}},"more":1,{by_agent}}}"#
            );
            let call = RawValue::from_string(call).expect("a value of JSON");
            let line = read(&answered("req-7", &call, "No."));
            let mut whole = json!({ "answers": answers, "metadata": { "source": "plan" } });
            whole["questions"] =
                serde_json::from_str(&format!("[{questions}]")).expect("questions");
            if answers == json!({}) {
                whole["response"] = json!("No.");
            }
            assert_eq!(line["response"]["response"]["updatedInput"], whole);
        }
        // Half of a character in a question is the same sign there and in the key of its answer.
        let cut = r#"{"questions":[{"question":"Which \ud83d"}]}"#;
        let cut = RawValue::from_string(cut.to_owned()).expect("a value of JSON");
        let line = read(&answered("req-8", &cut, "This one."));
        let decided = &line["response"]["response"]["updatedInput"];
        assert_eq!(decided["questions"][0]["question"], "Which \u{fffd}");
        assert_eq!(decided["answers"], json!({ "Which \u{fffd}": "This one." }));
        let deep = format!("{}{}", "[".repeat(300), "]".repeat(300));
        let deep = RawValue::from_string(deep).expect("a value of JSON");
        assert!(answer("req-9", &deep, "This one.").is_err());
    }
}
