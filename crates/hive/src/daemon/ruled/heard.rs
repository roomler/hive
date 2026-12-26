//! What the rules of the sanitizer say of an ask to which the list gave no answer in time ([`heard_after_all`]).
//!
//! What was seen in a text is put down before the ask (`crate::sanitizer::guards`), so it is there also where the list
//! was not reached. Whoever asked gives that on then, and no value goes on by the silence of the list.

use std::sync::Arc;

use hive_rules::contract::Answer;
use hive_rules::list::asker::Asked;
use hive_rules::list::record;
use hive_rules::sanitizer::rules::{self, Guards};

use crate::rules::hook::Decided;
use crate::sanitizer::guards::{HomeGuards, found_by};

/// Puts into `decided` what the rules of the sanitizer say of its ask where the list gave no answer in time, by what
/// was put down before it ([`unreached`](hive_rules::sanitizer::rules::unreached)): a prompt with a value is held, and
/// the masked result goes on. What a rule says so is a decision as any other, in the place of one that says that it
/// was not reached. Of each result that goes on cut, the model is told so beside it, whoever answered
/// ([`says_it_is_cut`](hive_rules::sanitizer::rules::says_it_is_cut)).
pub fn heard_after_all(guards: &Arc<HomeGuards>, decided: &mut Decided) {
    let asks = Arc::clone(guards) as Arc<dyn Guards>;
    let Decided {
        ask,
        asked,
        decisions,
        ..
    } = decided;
    if let Asked::Unreached { answer, .. } = asked {
        let before = answer.matched.len();
        *answer = rules::unreached(&asks, ask, answer.clone());
        for mut said in record::decisions(ask.point, answer).split_off(before) {
            said.found = found_by(said.rule.as_str(), ask, &*asks);
            decisions.retain(|decision| decision.rule != said.rule);
            decisions.push(said);
        }
    }
    let (Asked::Answered(answer) | Asked::Unreached { answer, .. }) = asked;
    let given = std::mem::replace(answer, Answer::go_on());
    *answer = rules::says_it_is_cut(&asks, ask, given);
}

#[cfg(test)]
mod tests {
    use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use hive_rules::contract::{Ask, Go, Point, Subject, Through, Typed};
    use hive_rules::list::asker::Unreached;
    use hive_rules::list::record::Outcome;
    use hive_rules::sanitizer::rules::{CALL, PROMPT, RESULT};
    use serde_json::json;
    use serde_json::value::to_raw_value;

    use super::*;
    use crate::rules::hook;
    use crate::sanitizer::guards::Beside;
    use crate::sanitizer::tests::{HANDLE, VALUE, guarding};

    fn ask(point: Point, subject: Subject) -> Ask {
        let at = Timestamp::from_unix_millis(7).expect("a time");
        let node = NodeId::new(at, [3; RANDOM_BYTES]);
        Ask::new(point, Through::Hook, at, node, subject)
    }

    fn tool() -> ExternalId {
        ExternalId::from_reported("Bash").expect("a tool")
    }

    /// A list that gave no answer in time lets no value by: what was seen before the ask is said, and it is a decision
    /// with its secrets as any other. A clean text goes on, and a call that a rule closes stays refused.
    #[test]
    fn a_list_that_gives_no_answer_lets_no_value_by() {
        let (sanitizer, ..) = guarding();
        sanitizer.ready();
        let guards = Arc::new(HomeGuards::new(sanitizer.clone()));
        let given = |text: &str| to_raw_value(&json!({"x": text})).expect("JSON");
        let after_all = |point: Point, subject: Subject| {
            let mut ask = ask(point, subject);
            ask.can = point.most();
            let beside = Beside {
                project: None,
                before: Some(sanitizer.sees(&ask.subject)),
            };
            guards.put(beside, &ask.subject);
            let mut answer = Answer::go_on();
            if point == Point::ToolAboutToRun {
                let reason = "No answer came.".to_owned();
                answer.go = Go::Refused {
                    by: CALL.parse().expect("a name"),
                    reason,
                };
            }
            let asked = Asked::Unreached {
                why: Unreached::TooLong,
                answer,
            };
            let mut decided = Decided {
                decisions: hook::decisions(point, &asked),
                started: ask.at,
                ended: ask.at,
                by: None,
                asked,
                ask,
            };
            heard_after_all(&guards, &mut decided);
            decided
        };
        let prompt = |text: &str| Subject::Prompt {
            text: text.to_owned(),
            typed: Typed::Person,
        };
        let call = |text: &str| Subject::ToolCall {
            tool: tool(),
            class: None,
            input: given(text),
        };
        let result = |text: &str| Subject::ToolResult {
            tool: tool(),
            class: None,
            output: given(text),
        };
        for (point, subject, rule) in [
            (Point::PromptSubmitted, prompt(VALUE), PROMPT),
            (Point::ToolAboutToRun, call(VALUE), CALL),
            (Point::ToolResultBack, result(VALUE), RESULT),
        ] {
            let decided = after_all(point, subject);
            let [said] = decided.decisions.as_slice() else {
                panic!("one decision: {decided:?}");
            };
            assert_eq!(said.rule.as_str(), rule);
            assert_eq!(said.outcome, Outcome::Applied, "{rule}");
            assert_eq!(said.found.len(), 1, "{rule}");
            let answer = decided.asked.answer();
            let gives = match &answer.go {
                Go::Held { by, reason, .. } | Go::Refused { by, reason } => {
                    assert_eq!(by.as_str(), rule);
                    reason.clone()
                }
                _ => answer.rewritten.clone().expect("a result").to_string(),
            };
            assert!(gives.contains(HANDLE) && !gives.contains(VALUE), "{gives}");
        }
        // Of a result that goes on cut the model is told so.
        let rows = to_raw_value(&json!({"rows": vec![7; 1 << 20], "x": VALUE})).expect("JSON");
        let long = Subject::ToolResult {
            tool: tool(),
            class: None,
            output: rows,
        };
        for (subject, is_cut) in [(long, true), (result(VALUE), false)] {
            let decided = after_all(Point::ToolResultBack, subject);
            let context = &decided.asked.answer().context;
            let says = |text: &String| text.contains("is not all that the tool gave");
            assert_eq!(context.iter().any(says), is_cut, "{context:?}");
        }
        let decided = after_all(Point::PromptSubmitted, prompt("Say hello."));
        assert!(decided.decisions.is_empty() && *decided.asked.answer() == Answer::go_on());
        let decided = after_all(Point::ToolResultBack, result("ok"));
        assert!(decided.decisions.is_empty() && *decided.asked.answer() == Answer::go_on());
        let decided = after_all(Point::ToolAboutToRun, call("ls"));
        assert_eq!(decided.decisions[0].outcome, Outcome::Unreached);
        assert!(matches!(decided.asked.answer().go, Go::Refused { .. }));
    }
}
