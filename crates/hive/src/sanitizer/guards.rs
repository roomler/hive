//! What the rules of the sanitizer ask in a daemon ([`Guards`]), and the events that say what they found
//! ([`found_by`], [`caught`]). And what they say where no daemon let them say it in time ([`unsearched`]).
//!
//! The rules ask on the thread of the asker, which may not wait: neither for the vault, which the
//! sanitizer of the home reads on a thread of its own, nor for the lock of the hub, nor for a search. So
//! whoever makes an ask puts down before it what is known beside it ([`HomeGuards::put`]).
//!
//! **No text is searched in an ask.** The rules have a few milliseconds, and an ask that takes longer holds up
//! those of every other session. The input of a hook is searched as it comes, on no thread that others wait
//! for, and nearly every one is clean: no part of it holds a value then either ([`SeenBefore::clean`]). Where
//! something was found in it, or it was not searched to its end, the text of the ask is searched by itself, on
//! the same thread ([`HomeSanitizer::sees`]). What nobody searched, or not in time, is not said to be clean: the
//! rules hold it, refuse it, or put words in its place. Those are written before the ask as well
//! ([`SeenBefore::nobody`]), and so is it judged before which files a call shows. Where a value came into the
//! vault between the search and the ask, or the file `sanitizer.toml` changed, the text counts as unchecked.
//!
//! **A list that gives no answer in time lets no value go on.** What was put down stands there also for whoever
//! asked, who gives that on then ([`unreached`](hive_rules::sanitizer::rules::unreached)).

use std::sync::{Arc, Mutex};

use hive_core::event::rule::Call;
use hive_core::event::secret::{Action, Caught, Door};
use hive_core::handle::SecretRef;
use hive_core::id::{ExternalId, ProjectId};
use hive_rules::contract::{Action as Act, Answer, Ask, Go, Subject, Typed};
use hive_rules::guard::halves::made_whole;
use hive_rules::sanitizer::denied::Judged;
use hive_rules::sanitizer::rules::{
    self, CALL, Guards, Look, OfText, PROMPT, RESULT, Seen, Unchecked, Unsearched, seen,
};
use serde::Deserialize;
use serde_json::value::RawValue;

use super::{HomeSanitizer, Known, Values, lock};

/// What was seen in the text of an ask before it.
#[derive(Clone, Debug)]
pub struct SeenBefore {
    seen: Arc<Seen>,
    /// The values by which it was searched, and none where nobody searched it.
    by: Option<Arc<Values>>,
}

impl SeenBefore {
    /// The text of an ask that an input brings which was searched by these values to its end, and in which
    /// nothing was found.
    pub fn clean(values: Arc<Values>) -> Self {
        Self {
            seen: Arc::new(Seen::clean()),
            by: Some(values),
        }
    }

    /// The text that `subject` carries, which nobody searched, or not in time. That takes some milliseconds for
    /// each 100 KB of a result, for which words are written here, so it is asked where a search is.
    pub fn nobody(subject: &Subject) -> Self {
        Self {
            seen: Arc::new(Seen::nobody(subject)),
            by: None,
        }
    }
}

impl HomeSanitizer {
    /// What stands in the text that `subject` carries, by the values that are known now. It takes some
    /// milliseconds for each 100 KB, so it is asked before the rules are, and on no thread that another session
    /// waits for.
    pub fn sees(&self, subject: &Subject) -> SeenBefore {
        let values = match self.known() {
            Known::Now(values) => Some(values),
            Known::Before { values, .. } => values,
        };
        let Some(values) = values else {
            return SeenBefore::nobody(subject);
        };
        SeenBefore {
            seen: Arc::new(seen(subject, &*values)),
            by: Some(values),
        }
    }
}

/// The text that the rules are asked about for `input`, that of a hook of Claude Code, as the adapter gives it to
/// them (`hooks/ask.rs` of `hive-claude`), or `None` where they are asked about none. The type of the tool is
/// said by nobody here. What was seen in another text than that of the ask counts for nothing, so a point that is
/// missed here holds a session and lets nothing by.
pub fn subject_of(input: &[u8]) -> Option<Subject> {
    #[derive(Deserialize)]
    struct Said {
        hook_event_name: String,
        #[serde(default)]
        prompt: Option<Box<RawValue>>,
        #[serde(default)]
        tool_name: Option<String>,
        #[serde(default)]
        tool_input: Option<Box<RawValue>>,
        #[serde(default)]
        tool_response: Option<Box<RawValue>>,
    }

    let said: Said = serde_json::from_slice(input).ok()?;
    let tool = || ExternalId::from_reported(said.tool_name.as_deref()?).ok();
    let or_null =
        |value: &Option<Box<RawValue>>| value.clone().unwrap_or_else(|| RawValue::NULL.to_owned());
    Some(match said.hook_event_name.as_str() {
        "UserPromptSubmit" => Subject::Prompt {
            text: serde_json::from_str(&made_whole(said.prompt?.get())).ok()?,
            typed: Typed::Nobody,
        },
        "PreToolUse" | "PermissionRequest" => Subject::ToolCall {
            tool: tool()?,
            class: None,
            input: or_null(&said.tool_input),
        },
        "PostToolUse" => Subject::ToolResult {
            tool: tool()?,
            class: None,
            output: or_null(&said.tool_response),
        },
        "SubagentStart" => Subject::Spawn {
            role: None,
            model: None,
            input: serde_json::from_slice(input).ok()?,
        },
        _ => return None,
    })
}

/// The same for an input of which the point alone reads, as where it names a member twice: a prompt or a result that
/// holds words of Hive in the place of its text, which nobody can say.
fn at_the_point_of(input: &[u8]) -> Option<Subject> {
    #[derive(Deserialize)]
    struct Said {
        hook_event_name: String,
    }

    let said: Said = serde_json::from_slice(input).ok()?;
    Some(match said.hook_event_name.as_str() {
        "UserPromptSubmit" => Subject::Prompt {
            text: String::new(),
            typed: Typed::Nobody,
        },
        "PostToolUse" => Subject::ToolResult {
            tool: ExternalId::from_reported("unknown").ok()?,
            class: None,
            output: serde_json::value::to_raw_value("a result that does not read").ok()?,
        },
        _ => return None,
    })
}

/// Whether `input`, that of a hook of Claude Code, does not read, or is at a point at which the rules are asked and
/// does not say what about. No rule can be asked then, and whoever is told so holds it.
pub fn does_not_read(input: &[u8]) -> bool {
    #[derive(Deserialize)]
    struct Said {
        #[serde(default)]
        hook_event_name: Option<String>,
    }

    const ASKED: [&str; 4] = [
        "UserPromptSubmit",
        "PreToolUse",
        "PermissionRequest",
        "PostToolUse",
    ];
    match serde_json::from_slice::<Said>(input) {
        Ok(Said {
            hook_event_name: Some(point),
        }) => ASKED.contains(&point.as_str()) && subject_of(input).is_none(),
        Ok(_) => false,
        Err(_) => true,
    }
}

/// What the rules of the sanitizer say to `input`, that of a hook of Claude Code, where nobody searched it for this
/// reason: a prompt is held, and words stand in the place of each string of a result, so that it keeps its shape.
/// Words alone stand in the place of one that does not read. `None` for every other input, and for a result with no
/// text. The hook program answers with it where the list gave no answer in time.
pub fn unsearched(input: &[u8], why: Unsearched) -> Option<Answer> {
    let subject = subject_of(input).or_else(|| at_the_point_of(input))?;
    let (action, context) = rules::unsearched(&subject, why)?;
    let mut answer = Answer {
        context,
        ..Answer::go_on()
    };
    match action {
        Act::Hold { reason } => {
            answer.go = Go::Held {
                by: PROMPT.parse().ok()?,
                reason,
                item: None,
            };
        }
        Act::Rewrite { with } => answer.rewritten = Some(with),
        _ => return None,
    }
    Some(answer)
}

/// What the job that makes an ask knows beside it.
#[derive(Clone, Debug, Default)]
pub struct Beside {
    /// The project of the session, or `None` where nobody can say it.
    pub project: Option<ProjectId>,
    /// What was seen in the text of the ask before it, or `None` where nobody searched it.
    pub before: Option<SeenBefore>,
}

/// All that the rules are told of an ask.
#[derive(Clone)]
struct Put {
    /// The text of the ask.
    of: OfText,
    project: Option<ProjectId>,
    before: SeenBefore,
    shows: Judged,
}

/// The sanitizer of a home, as its rules ask it.
pub struct HomeGuards {
    sanitizer: HomeSanitizer,
    put: Mutex<Option<Put>>,
}

impl HomeGuards {
    /// What the rules ask of `sanitizer`.
    pub fn new(sanitizer: HomeSanitizer) -> Self {
        Self {
            sanitizer,
            put: Mutex::default(),
        }
    }

    /// Puts down what is known beside the next ask, that about `subject`, in the place of what was known beside
    /// the last one. One job asks at a time. It judges here what a call shows, by at most 16 KiB of its words.
    pub fn put(&self, beside: Beside, subject: &Subject) {
        let put = self.told(beside, subject);
        *lock(&self.put) = Some(put);
    }

    fn told(&self, beside: Beside, subject: &Subject) -> Put {
        let Beside { project, before } = beside;
        let of = OfText::of(subject);
        // What was seen in another text says nothing of this one.
        let before = before.filter(|before| before.seen.is_of(&of));
        Put {
            of,
            project,
            before: before.unwrap_or_else(|| SeenBefore::nobody(subject)),
            shows: self.sanitizer.denied_in(project).judges(subject),
        }
    }
}

impl Guards for HomeGuards {
    fn look(&self, ask: &Ask) -> Look {
        let put = lock(&self.put).clone();
        // Every job puts down what it knows before it asks. Of an ask that comes without, or so late that another was
        // put down since, nobody looked at anything, and no time is left to search it now: the next one waits.
        let Some(Put {
            project,
            before,
            shows,
            ..
        }) = put.filter(|put| put.of.can_be(&ask.subject))
        else {
            return Look {
                open: false,
                seen: Arc::new(Seen::nothing(&ask.subject)),
                shows: Judged::Nobody,
            };
        };
        let open = match self.sanitizer.known_in(project) {
            Known::Now(now) => (before.by.as_ref()).is_none_or(|by| by.are_those_of(&now)),
            Known::Before { .. } => false,
        };
        Look {
            open,
            seen: before.seen,
            shows,
        }
    }

    fn unchecked(&self) -> Unchecked {
        match (self.sanitizer.unread(), self.sanitizer.closed()) {
            (Some(line), _) => Unchecked::File(line),
            (None, Some(_)) => Unchecked::Vault,
            // What is known now is another than that by which the text was searched.
            (None, None) => Unchecked::Changed,
        }
    }
}

/// The secrets for which the rule `rule` acted on `ask`, where it is one that goes by them. There are none
/// for those on files, and none where the rule stopped what nobody could check. An answer holds words alone, so
/// whoever records what a rule did asks this.
pub fn found_by(rule: &str, ask: &Ask, guards: &dyn Guards) -> Vec<SecretRef> {
    if ![PROMPT, CALL, RESULT].contains(&rule) {
        return Vec::new();
    }
    guards.look(ask).seen.secrets().to_vec()
}

/// The events for the `secrets` that the rule `rule` found and acted on, one for each, where `call` is the
/// call that the harness named. There is none where no door can be named: for another rule, and for a call
/// of which nobody knows the tool. What became of it is then a decision of a rule as any other is.
pub fn caught(rule: &str, call: Option<&Call>, secrets: &[SecretRef]) -> Vec<Caught> {
    let named = || call.map(|call| (call.harness_id.clone(), call.tool.clone()));
    let door = match rule {
        PROMPT => Some(Door::TypedPrompt {}),
        CALL => named().map(|(harness_id, tool)| Door::ToolCall { harness_id, tool }),
        RESULT => named().map(|(harness_id, tool)| Door::HarnessResult { harness_id, tool }),
        _ => None,
    };
    let of = |door: Door| {
        secrets.iter().map(move |secret| Caught {
            action: match (&door, secret) {
                (Door::TypedPrompt {}, _) => Action::Held,
                (Door::ToolCall { .. }, _) => Action::Refused,
                (_, SecretRef::Handle { .. }) => Action::Replaced,
                (_, SecretRef::Pattern { .. }) => Action::Masked,
            },
            secret: secret.clone(),
            door: door.clone(),
        })
    };
    door.into_iter().flat_map(of).collect()
}

#[cfg(test)]
mod tests {
    use hive_core::event::tool::ToolClass;
    use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use hive_rules::contract::{Point, Subject, Through, Typed};
    use hive_rules::sanitizer::rules::FILES;
    use serde_json::json;
    use serde_json::value::to_raw_value;

    use hive_registry::kinds::sanitizer::InForce;

    use super::super::tests::{HANDLE, VALUE, guarding};
    use super::*;

    fn ask(point: Point, subject: Subject) -> Ask {
        let at = Timestamp::from_unix_millis(7).expect("a time");
        Ask::new(
            point,
            Through::Hook,
            at,
            NodeId::new(at, [3; RANDOM_BYTES]),
            subject,
        )
    }

    fn tool() -> ExternalId {
        ExternalId::from_reported("Bash").expect("a tool")
    }

    /// A hook whose text nobody searched is answered in the name of the rule of its point: a prompt is held, and a
    /// result keeps its shape, with words in the place of each string that say why. No other input is answered.
    #[test]
    fn a_hook_that_nobody_searched_is_answered_by_the_rule_of_its_point() {
        let result = |response: serde_json::Value| {
            json!({
                "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_response": response,
            })
        };
        for (why, says, again) in [
            (Unsearched::Nobody, "in time", "again"),
            (Unsearched::Silent, "does not answer", "again later"),
            (Unsearched::Starts, "is starting", "again in a moment"),
            (Unsearched::Unknown, "`/clear`", "another"),
        ] {
            let prompt = json!({"hook_event_name": "UserPromptSubmit", "prompt": VALUE});
            let answer = unsearched(prompt.to_string().as_bytes(), why).expect("a hold");
            let Go::Held { by, reason, .. } = &answer.go else {
                panic!("a hold: {answer:?}");
            };
            assert!(by.as_str() == PROMPT && !reason.contains(VALUE), "{reason}");
            assert!(reason.contains(says) && reason.contains(again), "{reason}");
            assert!(answer.rewritten.is_none());

            let gave = result(json!({"stdout": VALUE, "interrupted": false}));
            let answer = unsearched(gave.to_string().as_bytes(), why).expect("a rewrite");
            assert_eq!(answer.go, Go::On);
            let with = answer.rewritten.expect("a result");
            let with: serde_json::Value = serde_json::from_str(with.get()).expect("JSON");
            assert_eq!(with["interrupted"], false);
            let text = with["stdout"].as_str().expect("a text");
            assert!(
                text.starts_with("[withheld: it ") && text.contains(says),
                "{text}"
            );
            assert_eq!(text.contains(again), why != Unsearched::Nobody, "{text}");
            // An agent that makes it again has to know that it ran.
            let ran = text.contains(". The call ran. ");
            assert_eq!(ran, why != Unsearched::Nobody, "{text}");
        }
        // The model is told of an image that gave way, since the point in its place says nothing.
        let image = |data: &str| json!([{"type": "image", "data": data, "mimeType": "image/png"}]);
        for (response, told) in [(image("iVBORw0KGgo/Planted"), 1), (json!([VALUE]), 0)] {
            let gave = result(response);
            let answer = unsearched(gave.to_string().as_bytes(), Unsearched::Silent);
            let context = answer.expect("a rewrite").context;
            assert_eq!(context.len(), told, "{context:?}");
            assert!(
                context
                    .iter()
                    .all(|text| text.contains("withheld an image"))
            );
        }
        // One that names a member twice does not read, and neither does a prompt that is no text.
        let twice =
            r#"{"hook_event_name":"PostToolUse","tool_response":"ok","tool_response":"planted"}"#;
        let answer = unsearched(twice.as_bytes(), Unsearched::Nobody).expect("a rewrite");
        let with = answer.rewritten.expect("a result");
        assert!(with.get().starts_with("\"[withheld: "), "{with}");
        for prompt in [json!({}), json!({"prompt": [VALUE]})] {
            let mut prompt = prompt;
            prompt["hook_event_name"] = "UserPromptSubmit".into();
            let answer = unsearched(prompt.to_string().as_bytes(), Unsearched::Nobody);
            assert!(
                matches!(answer.expect("a hold").go, Go::Held { .. }),
                "{prompt}"
            );
        }
        for other in [
            result(json!({"interrupted": false})),
            json!({
                "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": VALUE},
            }),
            json!({"hook_event_name": "Stop", "last_assistant_message": VALUE}),
            json!([]),
        ] {
            let input = other.to_string();
            assert_eq!(
                unsearched(input.as_bytes(), Unsearched::Silent),
                None,
                "{other}"
            );
        }
    }

    #[test]
    fn an_input_that_names_a_member_twice_or_is_cut_does_not_read() {
        for (input, unread) in [
            (
                r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_response":"a"}"#,
                false,
            ),
            (
                r#"{"hook_event_name":"PostToolUse","tool_name":"Bash"}"#,
                false,
            ),
            (
                r#"{"hook_event_name":"PostToolUse","tool_name":"Bash","tool_response":"a","tool_response":"b"}"#,
                true,
            ),
            (
                r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{},"tool_input":{}}"#,
                true,
            ),
            (r#"{"hook_event_name":"PreToolUse","tool_input":{}}"#, true),
            (r#"{"hook_event_name":"UserPromptSubmit"}"#, true),
            (
                r#"{"hook_event_name":"UserPromptSubmit","prompt":["a"]}"#,
                true,
            ),
            (
                r#"{"hook_event_name":"UserPromptSubmit","prompt":"a"}"#,
                false,
            ),
            (r#"{"hook_event_name":"UserPromptSubmit","prompt":"a"#, true),
            (
                r#"{"hook_event_name":"Stop","stop_hook_active":true,"stop_hook_active":true}"#,
                false,
            ),
            (r#"{"hook_event_name":"SessionStart"}"#, false),
            ("{}", false),
            ("", true),
        ] {
            assert_eq!(does_not_read(input.as_bytes()), unread, "{input}");
        }
    }

    /// Each match is one event for each secret, which its door allows, and which names no value.
    #[test]
    fn each_secret_that_a_rule_acted_on_is_one_event() {
        let (sanitizer, told, _) = guarding();
        sanitizer.ready();
        let guards = HomeGuards::new(sanitizer.clone());
        let text = format!("{VALUE} and ghp_{} and {VALUE}", "aB3dE6".repeat(6));
        let given = to_raw_value(&json!({"x": text.clone()})).expect("JSON");
        let call = Call {
            harness_id: None,
            tool: tool(),
        };
        let prompt = ask(
            Point::PromptSubmitted,
            Subject::Prompt {
                text: text.clone(),
                typed: Typed::Person,
            },
        );
        let runs = ask(
            Point::ToolAboutToRun,
            Subject::ToolCall {
                tool: tool(),
                class: None,
                input: given.clone(),
            },
        );
        let gave = ask(
            Point::ToolResultBack,
            Subject::ToolResult {
                tool: tool(),
                class: None,
                output: given,
            },
        );
        let put = |ask: &Ask| {
            let beside = Beside {
                project: None,
                before: Some(sanitizer.sees(&ask.subject)),
            };
            guards.put(beside, &ask.subject);
        };
        for (rule, ask, actions) in [
            (PROMPT, &prompt, [Action::Held, Action::Held]),
            (CALL, &runs, [Action::Refused, Action::Refused]),
            (RESULT, &gave, [Action::Replaced, Action::Masked]),
        ] {
            put(ask);
            let events = caught(rule, Some(&call), &found_by(rule, ask, &guards));
            let is: Vec<Action> = events.iter().map(|event| event.action).collect();
            assert_eq!(is, actions, "{rule}");
            for event in &events {
                assert_eq!(event.allowed(), Ok(()), "{event:?}");
                assert!(!format!("{event:?}").contains(VALUE));
            }
            assert!(matches!(
                &events[0].secret,
                SecretRef::Handle { handle } if handle.as_str() == HANDLE
            ));
        }
        // A rule on files found no secret, and a call without a name has no door.
        put(&runs);
        let secrets = found_by(CALL, &runs, &guards);
        assert_eq!(secrets.len(), 2);
        assert_eq!(found_by(FILES, &runs, &guards), []);
        assert_eq!(caught(FILES, Some(&call), &secrets), []);
        assert_eq!(caught(CALL, None, &secrets), []);
        // What is not open says so to the rules, with the values that were known last.
        told.closes(Some("locked"));
        told.guards(&[]);
        sanitizer.ready();
        put(&prompt);
        assert!(!guards.look(&prompt).open);
        assert_eq!(guards.unchecked(), Unchecked::Vault);
        assert_eq!(found_by(PROMPT, &prompt, &guards).len(), 2);
    }

    /// What was seen before an ask holds as long as the values are the same ones, and what nobody searched is
    /// not clean.
    #[test]
    fn what_was_seen_before_an_ask_holds_until_the_vault_changes() {
        let (sanitizer, told, _) = guarding();
        sanitizer.ready();
        let guards = HomeGuards::new(sanitizer.clone());
        let ask = ask(
            Point::PromptSubmitted,
            Subject::Prompt {
                text: "a".to_owned(),
                typed: Typed::Person,
            },
        );
        let looked = || {
            let look = guards.look(&ask);
            let why = (!look.open).then(|| guards.unchecked());
            (look.seen.is_clean(), why)
        };
        let is_clean = |before: Option<SeenBefore>| {
            let beside = Beside {
                project: None,
                before,
            };
            guards.put(beside, &ask.subject);
            looked()
        };
        let changed = Some(Unchecked::Changed);
        assert_eq!(looked(), (false, changed), "nobody put anything down yet");
        let before = Some(sanitizer.sees(&ask.subject));
        assert_eq!(is_clean(before.clone()), (true, None));
        assert_eq!(is_clean(None), (false, None));
        // What was seen in another text says nothing of this one, however like it that is, and neither does what was
        // put down before.
        for other in ["another", "b"] {
            let other = Subject::Prompt {
                text: other.to_owned(),
                typed: Typed::Person,
            };
            assert_eq!(is_clean(before.clone()), (true, None));
            assert_eq!(is_clean(Some(sanitizer.sees(&other))), (false, None));
            let beside = Beside {
                project: None,
                before: Some(sanitizer.sees(&other)),
            };
            guards.put(beside, &other);
            assert_eq!(looked(), (false, changed), "that is of another ask");
        }
        assert_eq!(is_clean(before.clone()), (true, None));
        assert_eq!(is_clean(None), (false, None));
        // Another value came into the vault between the search and the ask.
        told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
        sanitizer.ready();
        assert_eq!(is_clean(before), (true, changed));
        let Known::Now(values) = sanitizer.known() else {
            panic!("the vault is open")
        };
        assert_eq!(is_clean(Some(SeenBefore::clean(values))), (true, None));
        // So it is where the file `sanitizer.toml` changed, and where it does not read.
        let before = Some(sanitizer.sees(&ask.subject));
        let mut file = InForce::default();
        file.adds.execute = vec!["pass show".parse().expect("a command")];
        sanitizer.adds(file.clone());
        assert_eq!(is_clean(before), (true, changed));
        file.unread = Some(7);
        sanitizer.adds(file.clone());
        let before = Some(sanitizer.sees(&ask.subject));
        assert_eq!(is_clean(before), (true, Some(Unchecked::File(7))));
        file.unread = None;
        sanitizer.adds(file);
        let before = Some(sanitizer.sees(&ask.subject));
        assert_eq!(is_clean(before), (true, None));
    }

    /// The words for a result that nobody searched, and what a call shows, are there before the rules ask.
    #[test]
    fn what_goes_on_and_what_a_call_shows_are_known_before_the_ask() {
        let (sanitizer, ..) = guarding();
        let output = to_raw_value(&json!({"stdout": VALUE, "code": 7})).expect("JSON");
        let result = Subject::ToolResult {
            tool: tool(),
            class: None,
            output,
        };
        let result = ask(Point::ToolResultBack, result);
        let guards = HomeGuards::new(sanitizer);
        // Of an ask without one nobody looked at anything, and words stand over all that could hold a value.
        let looks = || {
            let look = guards.look(&result);
            assert!(!look.seen.is_clean() && !look.open);
            let with = look.seen.masked().expect("words").get();
            assert!(
                with.starts_with(r#"{"code":7,"stdout":"[withheld: it was not searched"#),
                "{with}"
            );
            look.shows
        };
        assert_eq!(looks(), Judged::Nobody);
        guards.put(Beside::default(), &result.subject);
        assert_ne!(looks(), Judged::Nobody);
        for (command, denied) in [("cat .env", true), ("ls", false)] {
            let call = Subject::ToolCall {
                tool: tool(),
                class: Some(ToolClass::Execute),
                input: to_raw_value(&json!({"command": command})).expect("JSON"),
            };
            let call = ask(Point::ToolAboutToRun, call);
            guards.put(Beside::default(), &call.subject);
            let shows = guards.look(&call).shows;
            assert_eq!(matches!(shows, Judged::Refused(_)), denied, "{shows:?}");
        }
    }
}
