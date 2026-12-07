//! The needs-you family: an item was raised, answered, or expired (`docs/concepts/needs-you.md`).
//!
//! An item belongs to the envelope's run, or to no run, as a held firing of a schedule or a limit
//! seen while nothing runs. It is raised by the envelope's agent, or by Hive itself
//! for a limit, a budget, a failure, a plan or a gate, and the raise names no actor. An answer
//! names who answered, a person or a standing rule, read through [`Decider`]: an agent never
//! answers, because a message from another agent is never a person's consent. Whether an answer
//! fits its item, and whether a rule may answer the item's kind, are rules between two events: the
//! daemon checks them with [`RaisedItem::fits`] before it writes the answer, and the record
//! [`NeedsYouItem`](crate::needs::NeedsYouItem) lists them as contradictions where late events
//! produce them all the same. An item raised for a permission names the event of the request it
//! is about, so that the harness's decision needs to name no item.
//!
//! The kinds have no key: Hive writes them, and an item that a harness raised by its own prompt is
//! written by one source, the one that the adapter of the harness names.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::body::BodyRef;
use crate::decider::Decider;
use crate::needs::{Answer, AnswerFields, NeedsYouId, RaisedItem};

/// `needs_you.raised`: a point where work cannot go on without the person.
///
/// The data is the item as it was raised, a leaf type of the needs module: its id, its kind, the
/// question and the options as bodies, the recommendation and the deadline. Serialised as
/// `{"id":"<id>","kind":{"kind":"question"},"question":"sha256:...","options":[...],"recommended":0,"deadline":null}`.
impl Kind for RaisedItem {
    const NAME: &'static str = "needs_you.raised";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `needs_you.answered`: a person, or a standing rule for the person, answered an item.
///
/// Who answered and when are the envelope's actor and time. The answer chooses an option by its
/// place, says something in the person's own words as a body, or both, and a rule says no words of
/// its own. A later answer may overturn an earlier one. Serialised as
/// `{"item":"<id>","choice":0,"text":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Answered {
    /// The item answered.
    pub item: NeedsYouId,
    /// The place of the chosen option, or `None`.
    pub choice: Option<u32>,
    /// The person's own words, as a body, or `None`.
    pub text: Option<BodyRef>,
}

impl Answered {
    /// The answer that this event fills into the item's record, from the envelope's actor and
    /// time.
    pub fn answer(&self, event: &EventFields) -> Result<Answer, EventError> {
        let actor = event.actor.clone().ok_or(EventError::NoActor)?;
        let by = Decider::try_from(actor).map_err(|_| EventError::Actor)?;
        Answer::new(AnswerFields {
            by,
            at: event.at,
            choice: self.choice,
            text: self.text.clone(),
        })
        .map_err(EventError::Needs)
    }
}

impl Kind for Answered {
    const NAME: &'static str = "needs_you.answered";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The event is checked by making the answer it fills in: it chooses an option, says
    /// something, or both, and a rule chooses an option without words of its own.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.answer(event).map(|_| ())
    }
}

/// `needs_you.expired`: an item's deadline passed with no answer, and the item was withdrawn.
///
/// Nobody acts in it, so it names no actor. Serialised as `{"item":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Expired {
    /// The item that expired.
    pub item: NeedsYouId,
}

impl Kind for Expired {
    const NAME: &'static str = "needs_you.expired";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::needs::NeedsError;

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"take-recommendation"}"#;

    #[test]
    fn an_item_is_raised_by_nobody_and_answered_by_a_person_or_a_rule() {
        let raised = |recommended: u32| {
            let option = format!(r#"{{"text":"{BODY}","then":"{BODY}"}}"#);
            format!(
                r#"{{"id":"{OTHER}","kind":{{"kind":"question"}},"question":"{BODY}","options":[{option}],"recommended":{recommended},"deadline":null}}"#
            )
        };
        round_trip(&text(
            EVENT,
            "needs_you.raised",
            &raised(0),
            "null",
            Depth::Run,
        ));
        let past = read(&text(
            EVENT,
            "needs_you.raised",
            &raised(1),
            "null",
            Depth::Run,
        ));
        assert!(matches!(past.unwrap_err(), EventError::Data { .. }));
        round_trip(&text(
            EVENT,
            "needs_you.raised",
            &raised(0),
            "null",
            Depth::Installation,
        ));
        let expired = format!(r#"{{"item":"{OTHER}"}}"#);
        round_trip(&text(
            EVENT,
            "needs_you.expired",
            &expired,
            "null",
            Depth::Run,
        ));
        let by_person = read(&text(
            EVENT,
            "needs_you.expired",
            &expired,
            PERSON,
            Depth::Run,
        ));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn an_answer_is_made_from_the_envelope_and_keeps_the_rules_of_an_answer() {
        let answered = |choice: &str, words: &str, actor: &str| {
            let data = format!(r#"{{"item":"{OTHER}","choice":{choice},"text":{words}}}"#);
            read(&text(EVENT, "needs_you.answered", &data, actor, Depth::Run))
        };
        let words = format!(r#""{BODY}""#);
        round_trip(&serde_json::to_string(&answered("0", &words, PERSON).unwrap()).unwrap());
        assert!(answered("null", &words, PERSON).is_ok());
        assert!(answered("0", "null", RULE).is_ok());
        let rule_words = answered("0", &words, RULE).unwrap_err();
        assert_eq!(rule_words, EventError::Needs(NeedsError::RuleWords));
        let empty = answered("null", "null", PERSON).unwrap_err();
        assert_eq!(empty, EventError::Needs(NeedsError::Empty));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(
            answered("0", "null", &agent).unwrap_err(),
            EventError::Actor
        );
        assert_eq!(
            answered("0", "null", "null").unwrap_err(),
            EventError::NoActor
        );
    }
}
