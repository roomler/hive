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
//! **An ask reads no file.** Whether the vault is still the one by which a text was searched is said by its files,
//! and a disk that others keep busy may take longer to say it than an ask has. So the job looks at them once, right
//! before the ask, and every rule goes by that look, as does what the job itself says of the ask after it. The job
//! looks again before it asks again. A value that comes into the vault while the list is asked is not looked for in
//! that ask, which is over in some milliseconds.
//!
//! **What is put down is for one ask.** No other takes it, however like its text is: of an ask beside which nothing
//! was put down nobody looked at anything, and it counts as unchecked ([`Of`]).
//!
//! **A list that gives no answer in time lets no value go on.** What was put down stands there also for whoever
//! asked, who gives that on then ([`unreached`](hive_rules::sanitizer::rules::unreached)).

use std::sync::{Arc, Mutex};

use hive_core::event::rule::Call;
use hive_core::event::secret::{Action, Caught, Door};
use hive_core::handle::SecretRef;
use hive_core::id::{AgentId, ExternalId, ProjectId, RunId, SessionId, TurnId};
use hive_core::time::Timestamp;
use hive_rules::contract::{Action as Act, Answer, Ask, Go, Point, Subject, Typed};
use hive_rules::guard::halves::made_whole;
use hive_rules::sanitizer::denied::Judged;
use hive_rules::sanitizer::rules::{
    self, CALL, Guards, Look, OfText, PROMPT, RESULT, Seen, Unchecked, Unsearched, seen,
};
use hive_store::projections::tree::Tree;
use serde::Deserialize;
use serde_json::value::RawValue;

use super::stands::Runs;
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
    /// The project of the session and where it runs, or `None` where nobody can say the project.
    pub project: Option<InProject>,
    /// What was seen in the text of the ask before it, or `None` where nobody searched it.
    pub before: Option<SeenBefore>,
}

/// Where a session runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InProject {
    /// The project of its run.
    pub project: ProjectId,
    /// The place in which it was started, or `None` where nobody can say it.
    pub runs: Option<Runs>,
}

impl Beside {
    /// What `tree` says beside `ask`, in whose text `before` was seen.
    pub fn of(tree: &Tree, ask: &Ask, before: Option<SeenBefore>) -> Self {
        let run = ask.run.and_then(|run| tree.run(run));
        let placed = ask.session.map(|session| tree.placements(session));
        let placed = placed.and_then(|mut placed| placed.pop());
        let place = placed.and_then(|(_, placement)| tree.place(placement.workspace()));
        Self {
            project: run.map(|run| InProject {
                project: run.project,
                // A folder that did not resolve is one of which the harness alone says where it is.
                runs: place.filter(|place| place.resolved).map(|place| Runs {
                    top: place.checkout.unwrap_or_else(|| place.folder.clone()),
                    folder: place.folder,
                }),
            }),
            before,
        }
    }
}

/// What a job is about to ask about ([`HomeGuards::put`]).
#[derive(Clone, Copy)]
pub enum Of<'a> {
    /// This ask, and no other takes what is put down for it.
    Ask(&'a Ask),
    /// This text, where the job does not say in which ask it goes. The first ask of it that looks is the one, and no
    /// other takes it from there on.
    Text(&'a Subject),
}

impl<'a> From<&'a Ask> for Of<'a> {
    fn from(ask: &'a Ask) -> Self {
        Self::Ask(ask)
    }
}

impl<'a> From<&'a Subject> for Of<'a> {
    fn from(subject: &'a Subject) -> Self {
        Self::Text(subject)
    }
}

/// Which ask it is, beside its text.
#[derive(Clone, Copy, PartialEq, Eq)]
struct OfAsk {
    point: Point,
    at: Timestamp,
    run: Option<RunId>,
    agent: Option<AgentId>,
    session: Option<SessionId>,
    turn: Option<TurnId>,
}

impl OfAsk {
    fn of(ask: &Ask) -> Self {
        Self {
            point: ask.point,
            at: ask.at,
            run: ask.run,
            agent: ask.agent,
            session: ask.session,
            turn: ask.turn,
        }
    }
}

/// All that the rules are told of an ask.
#[derive(Clone)]
struct Put {
    /// The text of the ask.
    of: OfText,
    /// Which ask it is, once that is known.
    ask: Option<OfAsk>,
    seen: Arc<Seen>,
    /// Why the text counts as unchecked, or `None` where it was searched by all that was known before the ask.
    unchecked: Option<Unchecked>,
    shows: Judged,
}

impl Put {
    /// What was put down, where that was for `ask`.
    fn beside(&mut self, ask: &Ask) -> Option<Self> {
        let of = OfAsk::of(ask);
        let is_its = self.of.can_be(&ask.subject) && *self.ask.get_or_insert(of) == of;
        is_its.then(|| self.clone())
    }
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

    /// Puts down what is known beside the next ask, that about `of`, in the place of what was known beside
    /// the last one. One job asks at a time, and it puts this down before each ask, also where it asks again. It
    /// judges here what a call shows, by at most 16 KiB of its words, and looks once at the files of the vault, so
    /// that the ask reads none (the module doc).
    pub fn put<'a>(&self, beside: Beside, of: impl Into<Of<'a>>) {
        let put = self.told(beside, of.into());
        *lock(&self.put) = Some(put);
    }

    fn told(&self, beside: Beside, of: Of<'_>) -> Put {
        let Beside { project, before } = beside;
        let (project, runs) = project.map_or((None, None), |of| (Some(of.project), of.runs));
        let (subject, ask) = match of {
            Of::Ask(ask) => (&ask.subject, Some(ask)),
            Of::Text(subject) => (subject, None),
        };
        let of = OfText::of(subject);
        // What was seen in another text says nothing of this one.
        let before = before.filter(|before| before.seen.is_of(&of));
        let before = before.unwrap_or_else(|| SeenBefore::nobody(subject));
        // Where no rule asks, nobody needs the look, and the text counts as unchecked without it.
        let is_asked = ask.is_none_or(|ask| rules::stand_at(ask.point));
        let unchecked = if is_asked {
            self.unchecked_in(project, before.by.as_ref())
        } else {
            Some(Unchecked::Changed)
        };
        Put {
            of,
            ask: ask.map(OfAsk::of),
            seen: before.seen,
            unchecked,
            shows: self.sanitizer.judges((project, runs.as_ref()), subject),
        }
    }

    /// Why a text of `project` that was searched `by` these values counts as unchecked now, or `None` where it does
    /// not. One that nobody searched says that itself.
    fn unchecked_in(
        &self,
        project: Option<ProjectId>,
        by: Option<&Arc<Values>>,
    ) -> Option<Unchecked> {
        match self.sanitizer.known_in(project) {
            // What is known now is another than that by which the text was searched.
            Known::Now(now) => by
                .is_some_and(|by| !by.are_those_of(&now))
                .then_some(Unchecked::Changed),
            Known::Before { .. } => {
                let unread = self.sanitizer.unread();
                Some(unread.map_or(Unchecked::Vault, Unchecked::File))
            }
        }
    }
}

impl Guards for HomeGuards {
    fn look(&self, ask: &Ask) -> Look {
        let put = lock(&self.put).as_mut().and_then(|put| put.beside(ask));
        // Every job puts down what it knows before it asks. Of an ask that comes without, or so late that another was
        // put down since, nobody looked at anything, and no time is left to search it now: the next one waits.
        let Some(put) = put else {
            return Look {
                open: false,
                seen: Arc::new(Seen::nothing(&ask.subject)),
                shows: Judged::Nobody,
            };
        };
        Look {
            open: put.unchecked.is_none(),
            seen: put.seen,
            shows: put.shows,
        }
    }

    fn unchecked(&self) -> Unchecked {
        let unchecked = lock(&self.put).as_ref().and_then(|put| put.unchecked);
        // Of an ask beside which nothing was put down nobody can say more.
        unchecked.unwrap_or(Unchecked::Changed)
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

    use std::sync::atomic::{AtomicUsize, Ordering};

    use hive_core::clock::SimulatedClock;
    use hive_rules::contract::{Rule, Verdict};

    use super::super::own::Own;
    use super::super::tests::{HANDLE, Told, VALUE, guarding};
    use super::super::{AllowKey, Closed, Guarded, Mark, Matcher, WITHIN};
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

    /// A vault that counts how often its files are looked at.
    struct Counted {
        told: Arc<Told>,
        looks: Arc<AtomicUsize>,
    }

    impl Guarded for Counted {
        fn mark(&self) -> Mark {
            self.looks.fetch_add(1, Ordering::SeqCst);
            self.told.mark()
        }

        fn matcher(&self) -> Result<Matcher, Closed> {
            self.told.matcher()
        }

        fn keeps_a_short_one(&self) -> Result<bool, Closed> {
            self.told.keeps_a_short_one()
        }

        fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
            self.told.allow_key()
        }
    }

    /// The disk may take longer than an ask has. So the files of the vault are looked at before the ask, and neither
    /// a rule nor whoever asked looks at them again: not where the text is clean, nor where a value stands in it, nor
    /// where the vault changed or is closed. Each ask has a look of its own, also one that is made again.
    #[test]
    fn an_ask_looks_at_no_file_of_the_vault() {
        let (told, looks) = (Arc::new(Told::default()), Arc::new(AtomicUsize::new(0)));
        told.guards(&[(HANDLE, VALUE)]);
        let clock = SimulatedClock::new(Timestamp::from_unix_millis(0).expect("a time"));
        let counted = Counted {
            told: Arc::clone(&told),
            looks: Arc::clone(&looks),
        };
        let sanitizer = HomeSanitizer::waiting(
            Box::new(counted),
            Vec::new(),
            Own::of(None),
            Arc::new(clock),
            WITHIN,
        );
        sanitizer.ready();
        let home = Arc::new(HomeGuards::new(sanitizer.clone()));
        let guards = Arc::clone(&home) as Arc<dyn Guards>;
        let mut asked = rules::rules(&guards);
        asked.push(rules::last(&guards));
        let looked = || looks.load(Ordering::SeqCst);
        // What the rules say to `ask`, whose text was searched `before`, and how many of them were asked.
        let says = |ask: &Ask, before: &SeenBefore| -> (Vec<Verdict>, usize) {
            let at_first = looked();
            let beside = Beside {
                project: None,
                before: Some(before.clone()),
            };
            home.put(beside, ask);
            let of_the_job = looked();
            assert!(of_the_job > at_first, "nobody looked for this ask");
            let stand: Vec<&Arc<dyn Rule>> = (asked.iter())
                .filter(|rule| rule.points().contains(&ask.point))
                .collect();
            let said = stand.iter().filter_map(|rule| rule.evaluate(ask)).collect();
            for rule in &stand {
                drop(found_by(rule.name().as_str(), ask, &*guards));
            }
            let answer = rules::unreached(&guards, ask, Answer::go_on());
            let rewritten = answer.rewritten.or_else(|| to_raw_value(&json!({})).ok());
            let answer = Answer {
                rewritten,
                ..Answer::go_on()
            };
            drop(rules::says_it_is_cut(&guards, ask, answer));
            assert_eq!(
                looked(),
                of_the_job,
                "{:?}: it looks at the disk",
                ask.point
            );
            (said, stand.len())
        };
        let of = |text: &str| {
            let given = to_raw_value(&json!({ "command": text })).expect("JSON");
            let mut asks = [
                ask(
                    Point::PromptSubmitted,
                    Subject::Prompt {
                        text: text.to_owned(),
                        typed: Typed::Person,
                    },
                ),
                ask(
                    Point::ToolAboutToRun,
                    Subject::ToolCall {
                        tool: tool(),
                        class: Some(ToolClass::Execute),
                        input: given.clone(),
                    },
                ),
                ask(
                    Point::ToolResultBack,
                    Subject::ToolResult {
                        tool: tool(),
                        class: Some(ToolClass::Execute),
                        output: given,
                    },
                ),
            ];
            for ask in &mut asks {
                ask.can = ask.point.most();
            }
            asks
        };
        for (ask, stand) in of("ls").iter().zip([1, 3, 1]) {
            assert_eq!(says(ask, &sanitizer.sees(&ask.subject)), (vec![], stand));
        }
        for ask in &of(VALUE) {
            let (said, _) = says(ask, &sanitizer.sees(&ask.subject));
            assert_eq!(said.len(), 1, "{:?}: {said:?}", ask.point);
        }
        // A value came into the vault since the search, and then the vault is closed: a prompt and a call do not go on
        // as clean ones. A result does, which its rule judges by what was found in it alone.
        let acts = [1, 1, 0];
        let clean = of("ls").map(|ask| (sanitizer.sees(&ask.subject), ask));
        told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
        sanitizer.ready();
        for ((before, ask), acts) in clean.iter().zip(acts) {
            let said = says(ask, before).0;
            assert_eq!(said.len(), acts, "{:?}: it changed", ask.point);
        }
        told.closes(Some("locked"));
        told.guards(&[]);
        sanitizer.ready();
        for ((before, ask), acts) in clean.iter().zip(acts) {
            assert_eq!(says(ask, before).0.len(), acts, "{:?}: closed", ask.point);
        }
    }

    /// What is put down is for one ask. Another one with the very same text, beside which nothing was put down,
    /// counts as unchecked, whether the first one looked before it or not, and whatever tells the two apart.
    #[test]
    fn no_ask_takes_what_was_put_down_for_another() {
        let (sanitizer, ..) = guarding();
        sanitizer.ready();
        let guards = HomeGuards::new(sanitizer.clone());
        let input = to_raw_value(&json!({"command": "ls"})).expect("JSON");
        let call = Subject::ToolCall {
            tool: tool(),
            class: Some(ToolClass::Execute),
            input,
        };
        let at = |millis: i64| Timestamp::from_unix_millis(millis).expect("a time");
        let its = ask(Point::ToolAboutToRun, call.clone());
        let others: [fn(&mut Ask, Timestamp); 6] = [
            |ask, at| ask.at = at,
            |ask, _| ask.point = Point::PermissionRequested,
            |ask, at| ask.run = Some(RunId::new(at, [4; RANDOM_BYTES])),
            |ask, at| ask.agent = Some(AgentId::new(at, [4; RANDOM_BYTES])),
            |ask, at| ask.session = Some(SessionId::new(at, [4; RANDOM_BYTES])),
            |ask, at| ask.turn = Some(TurnId::new(at, [4; RANDOM_BYTES])),
        ];
        let is_checked = |ask: &Ask| {
            let look = guards.look(ask);
            assert_eq!(look.open, look.seen.is_clean(), "one look says both");
            look.open
        };
        let beside = || Beside {
            project: None,
            before: Some(sanitizer.sees(&call)),
        };
        assert!(!is_checked(&its), "nothing was put down yet");
        for (n, differs) in others.into_iter().enumerate() {
            let mut other = its.clone();
            differs(&mut other, at(8));
            guards.put(beside(), &its);
            assert!(!is_checked(&other), "{n}: it takes that of an ask to come");
            assert!(is_checked(&its), "{n}");
            assert!(!is_checked(&other), "{n}: it takes that of the ask before");
            // Where the job names the text alone, the first ask of it is the one.
            guards.put(beside(), &call);
            assert!(is_checked(&its), "{n}");
            assert!(!is_checked(&other), "{n}: it takes that of the ask before");
            assert!(is_checked(&its), "{n}");
        }
    }

    /// An ask that is made again is looked at again. A value that came into the vault since the ask before it is not
    /// known to be in its text or not, so the text counts as unchecked then.
    #[test]
    fn an_ask_that_is_made_again_is_looked_at_again() {
        let (sanitizer, told, _) = guarding();
        sanitizer.ready();
        let guards = HomeGuards::new(sanitizer.clone());
        let subject = Subject::Prompt {
            text: "planted-second-value".to_owned(),
            typed: Typed::Person,
        };
        let again = ask(Point::PromptSubmitted, subject);
        let before = sanitizer.sees(&again.subject);
        let put = || {
            let beside = Beside {
                project: None,
                before: Some(before.clone()),
            };
            guards.put(beside, &again);
        };
        put();
        assert!(guards.look(&again).open);
        told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
        sanitizer.ready();
        assert!(guards.look(&again).open, "the ask goes by one look");
        put();
        assert!(!guards.look(&again).open);
        assert_eq!(guards.unchecked(), Unchecked::Changed);
    }

    /// Where no rule of the sanitizer stands nobody looks at the vault, and the text is not said to be checked.
    #[test]
    fn where_no_rule_asks_nobody_looks() {
        let (sanitizer, ..) = guarding();
        sanitizer.ready();
        let guards = HomeGuards::new(sanitizer.clone());
        for point in Point::ALL {
            let ask = ask(*point, Subject::Lifecycle);
            let beside = Beside {
                project: None,
                before: Some(sanitizer.sees(&ask.subject)),
            };
            guards.put(beside, &ask);
            assert_eq!(guards.look(&ask).open, rules::stand_at(*point), "{point:?}");
        }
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
