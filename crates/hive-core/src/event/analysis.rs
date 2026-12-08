//! The analysis family: a finding was recorded, a proposal was made, a proposal was decided
//! (`docs/concepts/analyser.md`, `docs/concepts/optimizer.md`).
//!
//! A finding is recorded by a detector, which is a rule and the actor, or by the diagnosis, which
//! is the envelope's agent and names no actor. With no actor, the envelope's agent found it, so an
//! envelope that names no agent, as for a finding over many runs, names the rule that found it, and
//! a detector's envelope names no agent: the envelope says who found it, and the data whom it
//! concerns. A proposal is made the same way. A proposal is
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
    Finder, Finding, ProposalDecision, ProposalDecisionFields, ProposalId, ProposalVerdict,
    ProposedChange,
};
use crate::id::{ExternalId, WorkspaceId};

/// Who may record a finding or make a proposal: a detector, which is a rule, in an envelope that
/// names no agent, or with no actor the envelope's agent that diagnosed it, which an envelope with
/// no agent does not have. A rule in an envelope with an agent is too deep, since the envelope says
/// who found it and the data whom it concerns. It says who it was: the detector with the project
/// that declares it, or the diagnosis.
fn by_rule_or_agent(event: &EventFields) -> Result<Finder, EventError> {
    match (&event.actor, event.agent) {
        (Some(Actor::Rule { .. }), Some(_)) => Err(EventError::TooDeep),
        (Some(Actor::Rule { project, .. }), None) => Ok(Finder::Detector { project: *project }),
        (None, Some(_)) => Ok(Finder::Diagnosis),
        (None, None) => Err(EventError::NoActor),
        (Some(_), _) => Err(EventError::Actor),
    }
}

/// `analysis.finding_recorded`: a fact from one run or from several, with its evidence.
///
/// The data is the finding, a leaf type of the finding module. It belongs to the run it is about,
/// or, for a finding over several runs, names them in its data, two or more, ascending and each
/// once. Only the diagnosis over many runs, in a run of its own, names one run in its data, which
/// is not the envelope's: a detector's finding about one run sits in it and names none, and a
/// finding in an envelope with no run names two or more, or none. The actor is none or a rule: the
/// detector that found it, a rule, whose envelope names no agent, and none for a finding of the
/// diagnosis, the envelope's agent. The agent that a finding concerns is in its data. Serialised as
/// `{"id":"<id>","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"statement":"sha256:...","evidence":"sha256:..."}`.
impl Kind for Finding {
    const NAME: &'static str = "analysis.finding_recorded";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// A detector or the diagnosis found it, and its runs keep [`Finding::rules`].
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let by = by_rule_or_agent(event)?;
        self.rules(event.run, by).map_err(EventError::Finding)
    }
}

/// `analysis.proposal_made`: a change to a definition was proposed, as a diff.
///
/// The data is the change as proposed, a leaf type of the finding module, with the findings behind
/// it, the effect expected, and the saving per day it names. The actor is none or a rule: the
/// detector that made it, a rule, whose envelope names no agent, and none for a proposal of the
/// diagnosis, the envelope's agent.
///
/// A proposal can name two projects, and they are two facts. The project of the actor says whose
/// detector made it, and the proposal's project says where it is listed. They can differ, since a
/// detector is inherited down the tree and a proposal can move a fact to a parent. A proposal that
/// names no project, for the person's own file, is made by a detector of the installation's own
/// ([`made_by`](crate::finding::ProposedChangeFields::made_by)). Serialised as its fields.
impl Kind for ProposedChange {
    const NAME: &'static str = "analysis.proposal_made";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// A detector or the diagnosis made it, and one for the person's own file a detector of the
    /// installation's own.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let by = by_rule_or_agent(event)?;
        self.made_by(by).map_err(EventError::Finding)
    }
}

/// `analysis.proposal_decided`: a person accepted, edited and accepted, or rejected a proposal.
///
/// Who decided and when are the envelope's actor and time. The actor is a person: only a person
/// decides. An accepted proposal names the commit to the definition file once there is one, with
/// the workspace in whose repository it lies where that is known, and a rejected one names neither.
/// Serialised as `{"proposal":"<id>","verdict":"accepted","commit":"3f9a0c1","workspace":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposalDecided {
    /// The proposal.
    pub proposal: ProposalId,
    /// What the person decided.
    pub verdict: ProposalVerdict,
    /// The commit that made the change, or `None`.
    pub commit: Option<ExternalId>,
    /// The workspace in whose repository the commit lies, or `None` where it is not known. Only a
    /// commit names one.
    pub workspace: Option<WorkspaceId>,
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
            workspace: self.workspace,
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
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, RUN, read, round_trip, text};
    use crate::finding::FindingError;

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const RULE: &str = r#"{"kind":"rule","rule":"retry-detector","project":null}"#;

    #[test]
    fn a_finding_and_a_proposal_come_from_a_detector_or_the_diagnosis() {
        let finding = format!(
            r#"{{"id":"{OTHER}","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"statement":"{BODY}","evidence":"{BODY}"}}"#
        );
        let change = |findings: &str| {
            format!(
                r#"{{"id":"{EVENT}","project":"{OTHER}","target":{{"kind":"carried"}},"findings":[{findings}],"diff":"{BODY}","effect":"{BODY}","saving_per_day":250000,"reverts":null}}"#
            )
        };
        let one = format!(r#""{OTHER}""#);
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &finding,
            "null",
            Depth::Agent,
        ));
        round_trip(&text(
            EVENT,
            "analysis.proposal_made",
            &change(&one),
            "null",
            Depth::Session,
        ));
        for depth in [Depth::Agent, Depth::Session, Depth::Turn] {
            for (kind, data) in [
                ("analysis.finding_recorded", finding.clone()),
                ("analysis.proposal_made", change(&one)),
            ] {
                assert_eq!(
                    read(&text(EVENT, kind, &data, RULE, depth)).err(),
                    Some(EventError::TooDeep),
                    "{kind} by a rule in an envelope with an agent ({depth:?}) is read. The envelope says who found it and the data whom it concerns, so a detector's envelope names no agent: hold that in by_rule_or_agent in src/event/analysis.rs and refuse a breach with EventError::TooDeep"
                );
            }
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

    /// A proposal for the person's own file names no project, and only a detector of the
    /// installation's own makes one. A proposal listed in a project may come from a detector of
    /// another project, since the project of the actor and the project of the proposal are two
    /// facts.
    #[test]
    fn a_proposal_for_the_own_file_comes_from_a_detector_of_the_installation() {
        let change = |project: &str| {
            format!(
                r#"{{"id":"{EVENT}","project":{project},"target":{{"kind":"carried"}},"findings":["{OTHER}"],"diff":"{BODY}","effect":"{BODY}","saving_per_day":null,"reverts":null}}"#
            )
        };
        let own = change("null");
        let listed = change(&format!(r#""{OTHER}""#));
        let of_project = format!(r#"{{"kind":"rule","rule":"retry-detector","project":"{RUN}"}}"#);
        for depth in [Depth::Installation, Depth::Run] {
            round_trip(&text(EVENT, "analysis.proposal_made", &own, RULE, depth));
            round_trip(&text(
                EVENT,
                "analysis.proposal_made",
                &listed,
                &of_project,
                depth,
            ));
            assert_eq!(
                read(&text(
                    EVENT,
                    "analysis.proposal_made",
                    &own,
                    &of_project,
                    depth
                ))
                .err(),
                Some(EventError::Finding(FindingError::OwnFile)),
                "a proposal for the person's own file by a detector of a project ({depth:?}) is read. Such proposals never come from a detector that a project added: hold that in ProposedChangeFields::made_by in src/finding/mod.rs, which the check of analysis.proposal_made calls, and refuse a breach with FindingError::OwnFile"
            );
        }
        for depth in [Depth::Agent, Depth::Session, Depth::Turn] {
            round_trip(&text(
                EVENT,
                "analysis.proposal_made",
                &listed,
                "null",
                depth,
            ));
            assert_eq!(
                read(&text(EVENT, "analysis.proposal_made", &own, "null", depth)).err(),
                Some(EventError::Finding(FindingError::OwnFile)),
                "a proposal for the person's own file by the diagnosis ({depth:?}) is read. Such proposals never come from a project's agents, and every agent sits in a run of a project: hold that in ProposedChangeFields::made_by in src/finding/mod.rs and refuse a breach with FindingError::OwnFile"
            );
        }
    }

    #[test]
    fn a_finding_names_whom_it_concerns_and_the_runs_it_spans() {
        let finding = |agent: &str, runs: &str| {
            format!(
                r#"{{"id":"{OTHER}","about":"reliability","class":"work","step":null,"role":null,"agent":{agent},"runs":[{runs}],"statement":"{BODY}","evidence":"{BODY}"}}"#
            )
        };
        let concerned = format!(r#""{AGENT}""#);
        let two = format!(r#""{RUN_A}","{RUN_B}""#);
        let over_runs = finding(&concerned, &two);
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &over_runs,
            RULE,
            Depth::Installation,
        ));
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &over_runs,
            "null",
            Depth::Session,
        ));
        // A diagnosis over many runs, in a run of its own, found something about one other run.
        let one = finding("null", &format!(r#""{RUN_A}""#));
        round_trip(&text(
            EVENT,
            "analysis.finding_recorded",
            &one,
            "null",
            Depth::Agent,
        ));
        // A detector's finding about one run sits in that run and names none, and a finding in
        // an envelope with no run names two or more, or none.
        let of_project =
            format!(r#"{{"kind":"rule","rule":"retry-detector","project":"{OTHER}"}}"#);
        for detector in [RULE, of_project.as_str()] {
            for depth in [Depth::Installation, Depth::Run] {
                assert_eq!(
                    read(&text(
                        EVENT,
                        "analysis.finding_recorded",
                        &one,
                        detector,
                        depth
                    ))
                    .err(),
                    Some(EventError::Finding(FindingError::Runs)),
                    "analysis.finding_recorded by the detector {detector} at {depth:?} with the one run {RUN_A} is read. Only the diagnosis over many runs names one run, and a detector's finding about one run sits in that run: hold that in Finding::rules in src/finding/mod.rs, which the kind's check calls with who found it"
                );
            }
        }
        for runs in [
            format!(r#""{RUN}""#),
            format!(r#""{RUN_B}","{RUN_A}""#),
            format!(r#""{RUN_A}","{RUN_A}""#),
        ] {
            // The envelope names the run RUN, by a detector in the run or by a diagnosis in it.
            for (actor, depth) in [(RULE, Depth::Run), ("null", Depth::Agent)] {
                assert_eq!(
                    read(&text(
                        EVENT,
                        "analysis.finding_recorded",
                        &finding("null", &runs),
                        actor,
                        depth
                    ))
                    .err(),
                    Some(EventError::Finding(FindingError::Runs)),
                    "analysis.finding_recorded with the runs [{runs}] is read. A finding about the run it sits in names it in the envelope alone, and one over several names two or more, ascending and each once: hold that in Finding::rules in src/finding/mod.rs, which the kind's check calls with the envelope's run"
                );
            }
        }
    }

    const RUN_A: &str = "019af463-8f9b-7001-8203-0405060708a1";
    const RUN_B: &str = "019af463-8f9b-7001-8203-0405060708b2";

    #[test]
    fn only_a_person_decides_a_proposal_and_a_rejection_has_no_commit() {
        let in_workspace = |verdict: &str, commit: &str, workspace: &str| {
            let data = format!(
                r#"{{"proposal":"{OTHER}","verdict":"{verdict}","commit":{commit},"workspace":{workspace}}}"#
            );
            read(&text(
                EVENT,
                "analysis.proposal_decided",
                &data,
                PERSON,
                Depth::Installation,
            ))
        };
        let workspace = format!(r#""{AGENT}""#);
        round_trip(
            &serde_json::to_string(&in_workspace("edited", r#""3f9a0c1""#, &workspace).unwrap())
                .unwrap(),
        );
        for verdict in ["accepted", "edited", "rejected"] {
            assert_eq!(
                in_workspace(verdict, "null", &workspace).err(),
                Some(EventError::Finding(FindingError::Commit)),
                "analysis.proposal_decided {verdict} with a workspace and no commit is read. Only a commit names the workspace of its repository: hold that in ProposalDecisionFields::check in src/finding/mod.rs and refuse a breach with FindingError::Commit"
            );
        }
        let decided = |verdict: &str, commit: &str, actor: &str| {
            let data = format!(
                r#"{{"proposal":"{OTHER}","verdict":"{verdict}","commit":{commit},"workspace":null}}"#
            );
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
