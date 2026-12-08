//! The plan family: the planner matched a shape, checked the plan, asked a question and had it
//! answered, and the plan was approved or rejected (`docs/concepts/planner.md`).
//!
//! The plan belongs to the envelope's run, which the trigger opened, and every launched run passes
//! the planner, so the goal and the inputs of a run are the plan's. The planner is code, with an
//! agent only to word a question or to draft a shape, and its events name no actor. A decision
//! names who decided, read through [`Decider`]: a person, or a standing rule, and a rule never
//! edits. Whether a decision fits the plan (every need ready, a rule only where a rule may
//! approve, an approver where one is needed) spans two events: the daemon checks it with
//! [`ProposedPlan::admits`] and [`ProposedPlan::approver`] before it writes the decision. Only Hive
//! writes these kinds, and none of them has a key.

use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::body::BodyRef;
use crate::decider::Decider;
use crate::needs::{Answer, AnswerFields, NeedsYouOption};
use crate::plan::{
    BriefPart, InputName, PlanDecision, PlanDecisionFields, PlanError, ProposedPlan, ShapeSource,
    Verdict,
};
use crate::spine::Shape;

/// `plan.matched`: code matched the request or the trigger to a shape, or the planner's agent
/// drafted one.
///
/// A matched swarm or workflow names the version of its definition, and one agent names none, as
/// in the plan. Serialised as
/// `{"shape":{"kind":"workflow","workflow":"episode"},"source":{"kind":"matched","version":"14"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Matched {
    /// One agent, a swarm or a workflow.
    pub shape: Shape,
    /// Whether it was matched to a definition, with its version, or drafted.
    pub source: ShapeSource,
}

impl Kind for Matched {
    const NAME: &'static str = "plan.matched";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        let one_agent = matches!(self.shape, Shape::OneAgent {});
        match &self.source {
            ShapeSource::Matched { version } if version.is_some() == one_agent => {
                Err(EventError::Plan(PlanError::Version))
            }
            _ => Ok(()),
        }
    }
}

/// `plan.checked`: preflight checked the plan, and the plan stands as proposed.
///
/// The data is the plan as proposed, a leaf type of the plan module: the brief, the shape, the
/// inputs with where each came from, the needs with what preflight found, the estimate, and
/// whether it is over the budget or over a threshold the person set. The shape of the run is that
/// of its latest `plan.checked`, else of its latest `plan.matched`, else of its start
/// ([`shape_of`](crate::spine::shape_of)). An edit before approval is a new `plan.checked`, which
/// replaces the plan. Preflight is code and
/// names no actor.
impl Kind for ProposedPlan {
    const NAME: &'static str = "plan.checked";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `plan.question_asked`: the planner asked the person one question of its interview.
///
/// The whole interview is one needs-you item of the kind plan, and each question is an event of
/// its own, numbered from 1. It fills a heading of the brief or an input that the definition
/// declares and the request left out. The question and its options are bodies. A question can be
/// answered with one click, so it offers options and recommends one of them. Serialised as
/// `{"number":1,"about":{"kind":"brief","part":"scope"},"question":"sha256:...","options":[...],"recommended":0}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuestionAsked {
    /// Which question of the interview it is, from 1 to 4294967295.
    pub number: NonZeroU32,
    /// What it fills: a heading of the brief or an input.
    pub about: QuestionAbout,
    /// The question, as a body.
    pub question: BodyRef,
    /// The options, among them "as recommended".
    #[schemars(length(min = 1))]
    pub options: Vec<NeedsYouOption>,
    /// The place in `options` of the recommended one, from 0 to one less than the number of
    /// options.
    pub recommended: u32,
}

/// What a question of the interview fills: a heading of the brief, or an input of the run by its
/// name.
///
/// Serialised with its kind: `{"kind":"brief","part":"scope"}` or
/// `{"kind":"input","name":"episode"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum QuestionAbout {
    /// A heading of the brief.
    Brief {
        /// The heading.
        part: BriefPart,
    },
    /// An input of the run.
    Input {
        /// The input's name.
        name: InputName,
    },
}

impl Kind for QuestionAsked {
    const NAME: &'static str = "plan.question_asked";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// The recommended option is one that the question offers.
    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        let offered = usize::try_from(self.recommended).is_ok_and(|at| at < self.options.len());
        if !offered {
            return Err(EventError::Question);
        }
        Ok(())
    }
}

/// `plan.question_answered`: a question of the interview was answered.
///
/// Each answer is an event and a decision on record. The actor is a person or a rule. Who answered
/// and when are the envelope's actor and time, and the event is checked by making the answer, as
/// for any needs-you item. Serialised as `{"number":1,"choice":0,"text":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuestionAnswered {
    /// Which question of the interview it answers, from 1 to 4294967295.
    pub number: NonZeroU32,
    /// The place of the chosen option, from 0 to 4294967295, or `None`. Whether the question
    /// offers it is a rule between two events.
    pub choice: Option<u32>,
    /// The person's own words, as a body, or `None`.
    pub text: Option<BodyRef>,
}

impl QuestionAnswered {
    /// The answer that this event records, from the envelope's actor and time.
    pub fn answer(&self, event: &EventFields) -> Result<Answer, EventError> {
        Answer::new(AnswerFields {
            by: decider(event)?,
            at: event.at,
            choice: self.choice,
            text: self.text.clone(),
        })
        .map_err(EventError::Needs)
    }
}

impl Kind for QuestionAnswered {
    const NAME: &'static str = "plan.question_answered";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The event is checked by making the answer, as for any needs-you item: it chooses an option,
    /// says something, or both, and a rule chooses an option without words of its own.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.answer(event).map(|_| ())
    }
}

/// `plan.approved`: the plan was approved, as it is or after an edit, and the first agent of the
/// work may start.
///
/// The actor is a person or a rule: who approved, and only a person edits. A plan that nothing was
/// asked, assumed or drafted for needs no approver: it gets no approval event, and the first agent
/// of the work starts on the checked plan. Serialised as `{"edited":false}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Approved {
    /// Whether the plan was edited before it was approved.
    pub edited: bool,
}

impl Kind for Approved {
    const NAME: &'static str = "plan.approved";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let verdict = if self.edited {
            Verdict::Edited
        } else {
            Verdict::Approved
        };
        decision(event, verdict).map(|_| ())
    }
}

/// `plan.rejected`: the plan was rejected, so no agent of the work starts, and the run ends as
/// `not_started`.
///
/// The actor is a person or a rule: who rejected it, a person or a standing rule. One command
/// writes this event and the `run.ended` of the run as `not_started`, with one actor. Serialised as
/// `{}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rejected {}

impl Kind for Rejected {
    const NAME: &'static str = "plan.rejected";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        decision(event, Verdict::Rejected).map(|_| ())
    }
}

/// Who decided, from the envelope's actor: a person or a standing rule.
fn decider(event: &EventFields) -> Result<Decider, EventError> {
    let actor = event.actor.clone().ok_or(EventError::NoActor)?;
    Decider::try_from(actor).map_err(|_| EventError::Actor)
}

/// The decision that an event of approval or rejection fills into the plan's record, from the
/// envelope's actor and time.
pub fn decision(event: &EventFields, verdict: Verdict) -> Result<PlanDecision, EventError> {
    PlanDecision::new(PlanDecisionFields {
        by: decider(event)?,
        at: event.at,
        verdict,
    })
    .map_err(EventError::Plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, PERSON, read, round_trip, text};
    use crate::needs::NeedsError;
    use crate::strategy::{assert_covers, kinds_without_fields, question_about};

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"approve-nightly","project":null}"#;

    #[test]
    fn a_shape_is_matched_with_its_version_and_a_question_recommends_an_option() {
        let matched = |shape: &str, source: &str| {
            let data = format!(r#"{{"shape":{shape},"source":{source}}}"#);
            read(&text(EVENT, "plan.matched", &data, "null", Depth::Run))
        };
        let workflow = r#"{"kind":"workflow","workflow":"episode"}"#;
        let one = r#"{"kind":"one_agent"}"#;
        let version = r#"{"kind":"matched","version":"14"}"#;
        let none = r#"{"kind":"matched","version":null}"#;
        round_trip(&serde_json::to_string(&matched(workflow, version).unwrap()).unwrap());
        assert!(matched(one, none).is_ok());
        let wrong = EventError::Plan(PlanError::Version);
        assert_eq!(matched(workflow, none).unwrap_err(), wrong);
        assert_eq!(matched(one, version).unwrap_err(), wrong);
        let asked = |number: u32, recommended: u32| {
            let option = format!(r#"{{"text":"{BODY}","then":"{BODY}"}}"#);
            let data = format!(
                r#"{{"number":{number},"about":{{"kind":"brief","part":"scope"}},"question":"{BODY}","options":[{option}],"recommended":{recommended}}}"#
            );
            read(&text(
                EVENT,
                "plan.question_asked",
                &data,
                "null",
                Depth::Run,
            ))
        };
        round_trip(&serde_json::to_string(&asked(1, 0).unwrap()).unwrap());
        assert!(asked(u32::MAX, 0).is_ok());
        assert!(matches!(asked(0, 0).unwrap_err(), EventError::Data { .. }));
        assert_eq!(asked(1, 1).unwrap_err(), EventError::Question);
    }

    #[test]
    fn a_question_fills_a_heading_of_the_brief_or_an_input() {
        let asked = |about: &str| {
            let option = format!(r#"{{"text":"{BODY}","then":"{BODY}"}}"#);
            let data = format!(
                r#"{{"number":2,"about":{about},"question":"{BODY}","options":[{option}],"recommended":0}}"#
            );
            read(&text(
                EVENT,
                "plan.question_asked",
                &data,
                "null",
                Depth::Run,
            ))
        };
        round_trip(
            &serde_json::to_string(&asked(r#"{"kind":"input","name":"publish_at"}"#).unwrap())
                .unwrap(),
        );
        for broken in [
            r#"{"kind":"input","part":"scope"}"#,
            r#"{"kind":"brief","name":"episode"}"#,
            r#"{"kind":"input","name":"Publish At"}"#,
            r#""scope""#,
        ] {
            assert!(
                matches!(asked(broken), Err(EventError::Data { .. })),
                "{broken}"
            );
        }
        assert!(kinds_without_fields::<QuestionAbout>().is_empty());
        assert_covers(question_about());
    }

    #[test]
    fn a_decision_names_a_person_or_a_rule_and_a_rule_never_edits() {
        let event =
            |kind: &str, data: &str, actor: &str| read(&text(EVENT, kind, data, actor, Depth::Run));
        let approved = |edited: bool, actor: &str| {
            event("plan.approved", &format!(r#"{{"edited":{edited}}}"#), actor)
        };
        round_trip(&serde_json::to_string(&approved(false, RULE).unwrap()).unwrap());
        assert!(approved(true, PERSON).is_ok());
        assert_eq!(approved(false, "null").unwrap_err(), EventError::NoActor);
        assert_eq!(approved(true, "null").unwrap_err(), EventError::NoActor);
        let rule_edits = EventError::Plan(PlanError::RuleEdits);
        assert_eq!(approved(true, RULE).unwrap_err(), rule_edits);
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(approved(false, &agent).unwrap_err(), EventError::Actor);
        round_trip(&serde_json::to_string(&event("plan.rejected", "{}", RULE).unwrap()).unwrap());
        let nobody = event("plan.rejected", "{}", "null").unwrap_err();
        assert_eq!(nobody, EventError::NoActor);
        let answered = |data: &str, actor: &str| event("plan.question_answered", data, actor);
        let choice = r#"{"number":1,"choice":0,"text":null}"#;
        round_trip(&serde_json::to_string(&answered(choice, PERSON).unwrap()).unwrap());
        let words = format!(r#"{{"number":1,"choice":null,"text":"{BODY}"}}"#);
        let rule_words = answered(&words, RULE).unwrap_err();
        assert_eq!(rule_words, EventError::Needs(NeedsError::RuleWords));
        let zero = answered(r#"{"number":0,"choice":0,"text":null}"#, PERSON).unwrap_err();
        assert!(matches!(zero, EventError::Data { .. }), "{zero:?}");
    }
}
