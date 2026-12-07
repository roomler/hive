//! The analysis family: a finding was recorded, a proposal was made, a proposal was decided
//! (`docs/concepts/analyser.md`, `docs/concepts/optimizer.md`).
//!
//! A finding is recorded by a detector, which is a rule and the actor, or by the diagnosis, which
//! is the envelope's agent and names no actor. With no actor, the envelope's agent found it, so an
//! envelope that names no agent, as for a finding over many runs, names the rule that found it. A
//! proposal is made the same way. A proposal is
//! decided by a person only, read through [`PersonDecider`]: neither an agent nor a standing rule
//! can make a change. That a proposal names findings on record, that a decision names a proposal
//! on record, and that a revert names an accepted proposal span two events, and are the findings
//! of a projection. Only Hive writes these kinds, and none of them has a key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::decider::PersonDecider;
use crate::finding::{
    Finding, ProposalDecision, ProposalDecisionFields, ProposalId, ProposalVerdict, ProposedChange,
};
use crate::id::ExternalId;

/// Who may record a finding or make a proposal: a detector, which is a rule, or with no actor the
/// envelope's agent that diagnosed it, which an envelope with no agent does not have.
fn by_rule_or_agent(event: &EventFields) -> Result<(), EventError> {
    match (&event.actor, event.agent) {
        (Some(Actor::Rule { .. }), _) | (None, Some(_)) => Ok(()),
        (None, None) => Err(EventError::NoActor),
        (Some(_), _) => Err(EventError::Actor),
    }
}

/// `analysis.finding_recorded`: a fact from a run, with its evidence.
///
/// The data is the finding, a leaf type of the finding module. It belongs to the run it is about,
/// or to no run for a finding over many runs. Serialised as
/// `{"id":"<id>","about":"cost","class":null,"step":null,"role":null,"statement":"sha256:...","evidence":"sha256:..."}`.
impl Kind for Finding {
    const NAME: &'static str = "analysis.finding_recorded";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_rule_or_agent(event)
    }
}

/// `analysis.proposal_made`: a change to a definition was proposed, as a diff.
///
/// The data is the change as proposed, a leaf type of the finding module, with the findings behind
/// it, the effect expected, and the saving per day it names. Serialised as its fields.
impl Kind for ProposedChange {
    const NAME: &'static str = "analysis.proposal_made";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        by_rule_or_agent(event)
    }
}

/// `analysis.proposal_decided`: a person accepted, edited and accepted, or rejected a proposal.
///
/// Who decided and when are the envelope's actor and time, and only a person decides. An accepted
/// proposal names the commit to the definition file once there is one, and a rejected one none.
/// Serialised as `{"proposal":"<id>","verdict":"accepted","commit":"3f9a0c1"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposalDecided {
    /// The proposal.
    pub proposal: ProposalId,
    /// What the person decided.
    pub verdict: ProposalVerdict,
    /// The commit that made the change, or `None`.
    pub commit: Option<ExternalId>,
}

impl ProposalDecided {
    /// The decision that this event fills into the proposal's record.
    pub fn decision(&self, event: &EventFields) -> Result<ProposalDecision, EventError> {
        let actor = event.actor.clone().ok_or(EventError::NoActor)?;
        let by = PersonDecider::try_from(actor).map_err(|_| EventError::Actor)?;
        ProposalDecision::new(ProposalDecisionFields {
            by,
            at: event.at,
            verdict: self.verdict,
            commit: self.commit.clone(),
        })
        .map_err(EventError::Finding)
    }
}

impl Kind for ProposalDecided {
    const NAME: &'static str = "analysis.proposal_decided";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// The event is checked by making the decision it fills in.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.decision(event).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};
    use crate::finding::FindingError;

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"retry-detector"}"#;

    #[test]
    fn a_finding_and_a_proposal_come_from_a_detector_or_the_diagnosis() {
        let finding = format!(
            r#"{{"id":"{OTHER}","about":"cost","class":null,"step":null,"role":null,"statement":"{BODY}","evidence":"{BODY}"}}"#
        );
        let change = |findings: &str| {
            format!(
                r#"{{"id":"{EVENT}","project":null,"target":{{"kind":"carried"}},"findings":[{findings}],"diff":"{BODY}","effect":"{BODY}","saving_per_day":250000,"reverts":null}}"#
            )
        };
        let one = format!(r#""{OTHER}""#);
        for actor in [RULE, "null"] {
            round_trip(&text(
                EVENT,
                "analysis.finding_recorded",
                &finding,
                actor,
                Depth::Agent,
            ));
            round_trip(&text(
                EVENT,
                "analysis.proposal_made",
                &change(&one),
                actor,
                Depth::Session,
            ));
        }
        for depth in [Depth::Installation, Depth::Run] {
            round_trip(&text(
                EVENT,
                "analysis.finding_recorded",
                &finding,
                RULE,
                depth,
            ));
            let by_nobody = read(&text(
                EVENT,
                "analysis.proposal_made",
                &change(&one),
                "null",
                depth,
            ));
            assert_eq!(by_nobody.unwrap_err(), EventError::NoActor, "{depth:?}");
        }
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        for actor in [PERSON, agent.as_str()] {
            let by = read(&text(
                EVENT,
                "analysis.finding_recorded",
                &finding,
                actor,
                Depth::Run,
            ));
            assert_eq!(by.unwrap_err(), EventError::Actor);
        }
        let none = read(&text(
            EVENT,
            "analysis.proposal_made",
            &change(""),
            RULE,
            Depth::Installation,
        ));
        assert!(matches!(none.unwrap_err(), EventError::Data { .. }));
    }

    #[test]
    fn only_a_person_decides_a_proposal_and_a_rejection_has_no_commit() {
        let decided = |verdict: &str, commit: &str, actor: &str| {
            let data =
                format!(r#"{{"proposal":"{OTHER}","verdict":"{verdict}","commit":{commit}}}"#);
            read(&text(
                EVENT,
                "analysis.proposal_decided",
                &data,
                actor,
                Depth::Installation,
            ))
        };
        let commit = r#""3f9a0c1""#;
        round_trip(&serde_json::to_string(&decided("accepted", commit, PERSON).unwrap()).unwrap());
        assert!(decided("rejected", "null", PERSON).is_ok());
        let rejected = decided("rejected", commit, PERSON).unwrap_err();
        assert_eq!(rejected, EventError::Finding(FindingError::Commit));
        assert_eq!(
            decided("accepted", commit, RULE).unwrap_err(),
            EventError::Actor
        );
    }
}
