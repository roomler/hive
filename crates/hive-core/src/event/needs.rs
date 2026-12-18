//! The needs-you family: an item was raised, answered, expired, withdrawn or put aside
//! (`docs/concepts/needs-you.md`).
//!
//! An item belongs to the envelope's run, or to no run, as a held firing of a schedule or a limit
//! seen while nothing runs. It is raised by the envelope's agent, or by Hive itself for a limit, a
//! budget, a failure, a plan, a gate, a held firing or a handle, and the raise names no actor. An
//! item about an earlier event names that event, as a held firing names its `schedule.fired`, and
//! an event that an answer let happen names the item, as `secret.used` does. An answer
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

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::decider::Decider;
use crate::needs::{Answer, AnswerFields, FailureCause, NeedsYouId, NeedsYouKind, RaisedItem};
use crate::time::Timestamp;

/// `needs_you.raised`: a point where work cannot go on without the person.
///
/// The data is the item as it was raised, a leaf type of the needs module: its id, its kind, the
/// question and the options as bodies, the recommendation and the deadline. An item about a
/// crashed session sits at that session, and a gate sits in the run of its workflow. Serialised as
/// `{"id":"<id>","kind":{"kind":"question"},"question":"sha256:...","options":[...],"recommended":0,"deadline":null}`.
impl Kind for RaisedItem {
    const NAME: &'static str = "needs_you.raised";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// An item about a crashed session names that session, and a gate names its run.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let shallow = match &self.kind {
            NeedsYouKind::Failure {
                cause: FailureCause::Crashed {},
            } => event.session.is_none(),
            NeedsYouKind::Gate { .. } => event.run.is_none(),
            _ => false,
        };
        if shallow {
            return Err(EventError::TooShallow);
        }
        Ok(())
    }
}

/// `needs_you.answered`: a person, or a standing rule for the person, answered an item.
///
/// Who answered and when are the envelope's actor and time. The actor is a person or a rule. The
/// answer chooses an option by its place, says something in the person's own words as a body, or
/// both, and a rule says no words of its own. A later answer may overturn an earlier one.
/// Serialised as `{"item":"<id>","choice":0,"text":null}`.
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

/// `needs_you.withdrawn`: the cause of an item went away before an answer closed it.
///
/// The cause is the event that took it away: the harness's decision of the permission that the
/// item asked about, the end of the turn or the session that waited, or a new prompt into it. Hive
/// writes it, and nobody acts in it, so it names no actor. Serialised as
/// `{"item":"<id>","cause":"<event id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Withdrawn {
    /// The item withdrawn.
    pub item: NeedsYouId,
    /// The event that took the item's cause away.
    pub cause: EventId,
}

impl Kind for Withdrawn {
    const NAME: &'static str = "needs_you.withdrawn";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `needs_you.deferred`: a person put an item aside until a time.
///
/// The item stays open. Until the time it comes last in the inbox, and no standing rule takes it;
/// a later deferral of the same item replaces an earlier one. Who put it aside and when are the
/// envelope's actor and time. The actor is a person: a rule or an agent never puts an item aside.
/// Serialised as `{"item":"<id>","until":"2026-12-02T10:30:00.000Z"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Deferred {
    /// The item put aside.
    pub item: NeedsYouId,
    /// The time until which the item stays aside.
    pub until: Timestamp,
}

impl Kind for Deferred {
    const NAME: &'static str = "needs_you.deferred";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The actor is a person.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            _ => Err(EventError::Actor),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::needs::NeedsError;

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"take-recommendation","project":null}"#;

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
    fn a_crashed_session_is_raised_at_the_session_and_a_gate_in_its_run() {
        let raised = |kind: &str, depth: Depth| {
            let data = format!(
                r#"{{"id":"{OTHER}","kind":{kind},"question":"{BODY}","options":[],"recommended":null,"deadline":null}}"#
            );
            read(&text(EVENT, "needs_you.raised", &data, "null", depth)).map(|_| ())
        };
        let crashed = r#"{"kind":"failure","cause":{"kind":"crashed"}}"#;
        let gate = r#"{"kind":"gate","step":{"step":"publish","visit":1,"item":[]}}"#;
        let stopped = format!(
            r#"{{"kind":"failure","cause":{{"kind":"loop_stopped","iteration":"{EVENT}"}}}}"#
        );
        for depth in [Depth::Session, Depth::Turn] {
            assert_eq!(raised(crashed, depth), Ok(()), "{depth:?}");
        }
        for depth in [Depth::Installation, Depth::Run, Depth::Agent] {
            assert_eq!(
                raised(crashed, depth),
                Err(EventError::TooShallow),
                "needs_you.raised for a crashed session at the depth {depth:?} is read. A crash is of a session, so its item sits in that session: hold that in the kind's check in src/event/needs.rs and refuse a breach with EventError::TooShallow"
            );
        }
        for depth in [Depth::Run, Depth::Agent, Depth::Session, Depth::Turn] {
            assert_eq!(raised(gate, depth), Ok(()), "{depth:?}");
        }
        assert_eq!(
            raised(gate, Depth::Installation),
            Err(EventError::TooShallow),
            "needs_you.raised for a gate in no run is read. A gate is of a workflow's step, so its item sits in the workflow's run: hold that in the kind's check in src/event/needs.rs and refuse a breach with EventError::TooShallow"
        );
        // Any other kind may sit at any depth, a held firing or a limit at the installation.
        for depth in [Depth::Installation, Depth::Run, Depth::Turn] {
            assert_eq!(raised(&stopped, depth), Ok(()), "{depth:?}");
        }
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

    #[test]
    fn an_item_is_withdrawn_by_nobody_and_put_aside_by_a_person() {
        let withdrawn = format!(r#"{{"item":"{OTHER}","cause":"{EVENT}"}}"#);
        let withdraw = |actor: &str| {
            read(&text(
                EVENT,
                "needs_you.withdrawn",
                &withdrawn,
                actor,
                Depth::Turn,
            ))
        };
        round_trip(&serde_json::to_string(&withdraw("null").unwrap()).unwrap());
        assert_eq!(withdraw(PERSON).unwrap_err(), EventError::Actor);
        let deferred = format!(r#"{{"item":"{OTHER}","until":"2026-12-02T10:30:00.000Z"}}"#);
        let defer = |actor: &str| {
            read(&text(
                EVENT,
                "needs_you.deferred",
                &deferred,
                actor,
                Depth::Run,
            ))
        };
        round_trip(&serde_json::to_string(&defer(PERSON).unwrap()).unwrap());
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        for actor in [RULE, agent.as_str()] {
            assert_eq!(
                defer(actor).unwrap_err(),
                EventError::Actor,
                "needs_you.deferred with the actor {actor} is read. Only a person puts an item aside: hold that in the kind's check in src/event/needs.rs"
            );
        }
        assert_eq!(defer("null").unwrap_err(), EventError::NoActor);
    }
}
