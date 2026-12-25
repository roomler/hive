//! What the rules of the sanitizer ask in a daemon ([`Guards`]), and the events that say what they found
//! ([`found_by`], [`caught`]).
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
//! vault between the search and the ask, the text counts as one of a vault that is closed.
//!
//! **A list that gives no answer in time lets no value go on.** What was put down stands there also for whoever
//! asked, who gives that on then ([`unreached`](hive_rules::sanitizer::rules::unreached)).

use std::sync::{Arc, Mutex};

use hive_core::event::rule::Call;
use hive_core::event::secret::{Action, Caught, Door};
use hive_core::handle::SecretRef;
use hive_core::id::ProjectId;
use hive_rules::contract::{Ask, Subject};
use hive_rules::sanitizer::denied::Judged;
use hive_rules::sanitizer::rules::{CALL, Guards, Look, OfText, PROMPT, RESULT, Seen, seen};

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

/// What the job that makes an ask knows beside it.
#[derive(Clone, Debug, Default)]
pub struct Beside {
    /// The project of the session, or `None` where nobody can say it: only what the installation adds is
    /// then looked for.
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
        let (now, open) = match self.sanitizer.known_in(project) {
            Known::Now(values) => (Some(values), true),
            Known::Before { values, .. } => (values, false),
        };
        let is_by_these = |by: &Arc<Values>| now.is_some_and(|now| by.are_those_of(&now));
        Look {
            open: open && before.by.as_ref().is_none_or(is_by_these),
            seen: before.seen,
            shows,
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
            (look.seen.is_clean(), look.open)
        };
        let is_clean = |before: Option<SeenBefore>| {
            let beside = Beside {
                project: None,
                before,
            };
            guards.put(beside, &ask.subject);
            looked()
        };
        assert_eq!(looked(), (false, false), "nobody put anything down yet");
        let before = Some(sanitizer.sees(&ask.subject));
        assert_eq!(is_clean(before.clone()), (true, true));
        assert_eq!(is_clean(None), (false, true));
        // What was seen in another text says nothing of this one, however like it that is, and neither does what was
        // put down before.
        for other in ["another", "b"] {
            let other = Subject::Prompt {
                text: other.to_owned(),
                typed: Typed::Person,
            };
            assert_eq!(is_clean(before.clone()), (true, true));
            assert_eq!(is_clean(Some(sanitizer.sees(&other))), (false, true));
            let beside = Beside {
                project: None,
                before: Some(sanitizer.sees(&other)),
            };
            guards.put(beside, &other);
            assert_eq!(looked(), (false, false), "that is of another ask");
        }
        assert_eq!(is_clean(before.clone()), (true, true));
        assert_eq!(is_clean(None), (false, true));
        // Another value came into the vault between the search and the ask.
        told.guards(&[(HANDLE, VALUE), ("vault:shop/api", "planted-second-value")]);
        sanitizer.ready();
        assert_eq!(is_clean(before), (true, false));
        let Known::Now(values) = sanitizer.known() else {
            panic!("the vault is open")
        };
        assert_eq!(is_clean(Some(SeenBefore::clean(values))), (true, true));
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
