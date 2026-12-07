//! Findings and proposals (`docs/concepts/analyser.md`, `docs/concepts/optimizer.md`).
//!
//! A finding is a fact from a run, with its evidence. It is recorded once and never changes, so
//! [`Finding`] is a leaf type: the facts of the event finding recorded. The run it comes from, who
//! recorded it (a detector as a rule, the diagnosis as an agent) and when are the envelope's.
//!
//! A proposal is a change to a definition, written as a diff, with the findings behind it, the
//! effect expected and the number that will show whether it worked. It is made, and later decided.
//! The leaf types, which the events of the family analysis carry: the proposal as made, without
//! its decision ([`ProposedChange`]), and the [`ProposalVerdict`]. The record: [`Proposal`] is the
//! proposal as the events so far leave it, built from the change and the [`ProposalDecision`],
//! the part that the decision fills in. A proposal becomes a change only when a person accepts
//! it: the decision names a person, and neither an agent nor a standing rule can make it. The
//! rules of a proposal each lie within one event, so the record lists no contradiction.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::body::BodyRef;
use crate::check::checked_by;
use crate::cost::Money;
use crate::decider::PersonDecider;
use crate::id::{ExternalId, ProjectId, define_id};
use crate::name::{SwarmName, WorkflowName, WorkflowStepName};
use crate::spine::AgentRole;
use crate::time::Timestamp;

define_id! {
    /// The id of a finding.
    FindingId
}

define_id! {
    /// The id of a proposal.
    ProposalId
}

/// A fact from a run, with its evidence: the facts of the event finding recorded. A leaf type.
///
/// Findings are kept per workflow, step and role, so that a proposal can be weighted by how often
/// its finding recurs. The role is one of Hive, or one that a harness reported for a worker it
/// started, since the detectors run on runs started by hand as well. Serialised as
/// `{"id":"<id>","about":"cost","class":null,"step":null,"role":{"kind":"role","role":"coordinator"},"statement":"sha256:...","evidence":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// The finding's id, by which proposals name it.
    pub id: FindingId,
    /// What the finding is about.
    pub about: Topic,
    /// The class of a failure, for a finding that reads one, or `None`.
    pub class: Option<FailureClass>,
    /// The step of a workflow it is about, or `None`.
    pub step: Option<StepRef>,
    /// The role it is about, or `None`.
    pub role: Option<AgentRole>,
    /// The fact, in words, as a body.
    pub statement: BodyRef,
    /// The numbers it rests on, as a body.
    pub evidence: BodyRef,
}

/// What a finding is about: the rows of `analyser.md`, What detectors look for. Serialised as
/// `"cost"`, `"time"`, `"reliability"`, `"structure"`, `"script"` (work a script could do),
/// `"plan"` or `"carried"` (what was carried, the optimizer's).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    /// Cost.
    Cost,
    /// Time.
    Time,
    /// Reliability.
    Reliability,
    /// Structure.
    Structure,
    /// Work a script could do.
    Script,
    /// The plan.
    Plan,
    /// What was carried.
    Carried,
}

/// The class of a failure, which decides where it goes. Serialised as `"work"` (to the
/// coordinator, as a task), `"environment"` (to the person, as a needs-you item) or `"definition"`
/// (to a proposal).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureClass {
    /// The work.
    Work,
    /// The environment.
    Environment,
    /// The definition.
    Definition,
}

/// A step of a workflow. Serialised as `{"workflow":"<name>","step":"<name>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepRef {
    /// The workflow.
    pub workflow: WorkflowName,
    /// Its step.
    pub step: WorkflowStepName,
}

/// What a proposal changes: the levels of `analyser.md`, A step, or the whole workflow, and what
/// every session carries, the optimizer's. A leaf type.
///
/// Serialised with its kind: `{"kind":"step","workflow":"<name>","step":"<name>"}`,
/// `{"kind":"workflow","workflow":"<name>"}`, `{"kind":"swarm","swarm":"<name>"}`,
/// `{"kind":"beyond"}` (beyond one definition) or `{"kind":"carried"}`. The file a diff changes
/// is named in the diff.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    /// One step.
    Step {
        /// The workflow.
        workflow: WorkflowName,
        /// Its step.
        step: WorkflowStepName,
    },
    /// The workflow as a whole.
    Workflow {
        /// The workflow.
        workflow: WorkflowName,
    },
    /// The swarm as a whole.
    Swarm {
        /// The swarm.
        swarm: SwarmName,
    },
    /// Beyond one definition: a route, a role's prompt, a standing rule, a connector's tools, a
    /// pattern of the sanitizer.
    Beyond {},
    /// What every session carries: instruction files, memory, tool and skill lists.
    Carried {},
}

checked_by! {
    /// A change to a definition as it was proposed, without its decision. A leaf type: the facts
    /// of the event proposal made.
    ///
    /// It names at least one finding, each once and in order, and it reverts another proposal than
    /// itself. A proposal for the person's own instruction file belongs to no project, and is seen
    /// by nobody else. Serialised as its fields,
    /// `{"id":"<id>","project":"<id>","target":{"kind":"beyond"},"findings":["<id>"],"diff":"sha256:...","effect":"sha256:...","saving_per_day":null,"reverts":null}`.
    ProposedChange(ProposedChangeFields) = "ProposedChangeFields", FindingError
}

/// The fields of a proposed change, as they are written. [`ProposedChange::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposedChangeFields {
    /// The proposal's id.
    pub id: ProposalId,
    /// The project it is listed in, or `None` for a proposal for the person's own instruction
    /// file.
    pub project: Option<ProjectId>,
    /// What it changes.
    pub target: Target,
    /// The findings behind it, by id, in ascending order.
    #[schemars(length(min = 1), extend("uniqueItems" = true))]
    pub findings: Vec<FindingId>,
    /// The change, as a diff, as a body.
    pub diff: BodyRef,
    /// The effect expected and the number that will show whether it worked, as a body.
    pub effect: BodyRef,
    /// The saving it expects per day, by which proposals are ranked, or `None` where it names
    /// none.
    pub saving_per_day: Option<Money>,
    /// The accepted proposal it undoes, for a revert proposed after no effect appeared.
    pub reverts: Option<ProposalId>,
}

impl ProposedChangeFields {
    /// The rules of a proposed change: its findings, and what it reverts.
    fn check(&self) -> Result<(), FindingError> {
        let ordered = self.findings.windows(2).all(|pair| pair[0] < pair[1]);
        if self.findings.is_empty() || !ordered {
            return Err(FindingError::Findings);
        }
        if self.reverts == Some(self.id) {
            return Err(FindingError::Reverts);
        }
        Ok(())
    }
}

/// A change to a definition, proposed and then decided. The record, as the module says.
///
/// Serialised as `{"proposed":{...},"decision":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    /// The change as proposed.
    pub proposed: ProposedChange,
    /// The person's decision, or `None` while it is open.
    pub decision: Option<ProposalDecision>,
}

checked_by! {
    /// The person's decision on a proposal. The part of the record [`Proposal`] that the decision
    /// fills in.
    ///
    /// It names who decided in the shape of every other decision, and only a person can be named.
    /// A decision that rejects the proposal has no commit. Serialised as
    /// `{"by":{"kind":"person","person":"<id>"},"at":"...","verdict":"accepted","commit":"3f9a0c1"}`.
    ProposalDecision(ProposalDecisionFields) = "ProposalDecisionFields", FindingError
}

/// The fields of a decision on a proposal, as they are written. [`ProposalDecision::new`] checks
/// them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposalDecisionFields {
    /// The person.
    pub by: PersonDecider,
    /// When.
    pub at: Timestamp,
    /// What.
    pub verdict: ProposalVerdict,
    /// The commit to the definition file that made the change. It comes with the decision, in the
    /// one event that decides the proposal, and never in a later event: so the rule that a
    /// rejection has no commit lies within one event. `None` where the decision made no commit.
    pub commit: Option<ExternalId>,
}

impl ProposalDecisionFields {
    /// The rule of a decision: a rejection changes nothing, so it has no commit.
    fn check(&self) -> Result<(), FindingError> {
        if self.verdict == ProposalVerdict::Rejected && self.commit.is_some() {
            Err(FindingError::Commit)
        } else {
            Ok(())
        }
    }
}

/// What a person decided on a proposal. A leaf type. Serialised as `"accepted"`, `"edited"`
/// (accepted after an edit) or `"rejected"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProposalVerdict {
    /// Accepted as it is.
    Accepted,
    /// Edited, and accepted as edited.
    Edited,
    /// Rejected. The findings stay on record.
    Rejected,
}

/// A rule of a proposal that a value breaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FindingError {
    /// No finding, one twice, or out of order.
    Findings,
    /// A proposal that reverts itself.
    Reverts,
    /// A rejected proposal with a commit.
    Commit,
}

impl fmt::Display for FindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Findings => "a proposal names its findings, at least one, each once, in order",
            Self::Reverts => "a proposal reverts another proposal",
            Self::Commit => "a rejected proposal has no commit",
        })
    }
}

impl std::error::Error for FindingError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{
        any_proposal_decision_fields, any_proposed_change_fields, assert_covers, config, finding,
        kinds_without_fields, target,
    };
    use proptest::prelude::*;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";
    const LATER: &str = "019af463-8f9b-7002-8203-040506070809";
    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0";

    fn proposed(findings: &str, reverts: &str) -> String {
        format!(
            r#"{{"id":"{ID}","project":"{ID}","target":{{"kind":"step","workflow":"episode","step":"render"}},"findings":[{findings}],"diff":"{BODY}1","effect":"{BODY}2","saving_per_day":4000000,"reverts":{reverts}}}"#
        )
    }

    fn decision(verdict: &str, commit: &str) -> String {
        format!(
            r#"{{"by":{{"kind":"person","person":"{ID}"}},"at":"2026-12-06T15:25:00.000Z","verdict":"{verdict}","commit":{commit}}}"#
        )
    }

    fn change(findings: &str, reverts: &str) -> ProposedChangeFields {
        serde_json::from_str(&proposed(findings, reverts)).unwrap()
    }

    #[test]
    fn a_finding_is_written_with_what_it_is_about() {
        let json = format!(
            r#"{{"id":"{ID}","about":"reliability","class":"environment","step":{{"workflow":"episode","step":"render"}},"role":{{"kind":"role","role":"coordinator"}},"statement":"{BODY}1","evidence":"{BODY}2"}}"#
        );
        let read: Finding = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        // A role that a harness reported for a worker it started.
        let reported = json.replace(
            r#"{"kind":"role","role":"coordinator"}"#,
            r#"{"kind":"reported","name":"Code Reviewer"}"#,
        );
        let read: Finding = serde_json::from_str(&reported).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), reported);
        assert!(
            serde_json::from_str::<Finding>(&json.replace(
                r#"{"kind":"role","role":"coordinator"}"#,
                r#""coordinator""#
            ))
            .is_err()
        );
        let words = r#"["cost","time","reliability","structure","script","plan","carried"]"#;
        let topics: Vec<Topic> = serde_json::from_str(words).unwrap();
        assert_eq!(serde_json::to_string(&topics).unwrap(), words);
        let words = r#"["work","environment","definition"]"#;
        let classes: Vec<FailureClass> = serde_json::from_str(words).unwrap();
        assert_eq!(serde_json::to_string(&classes).unwrap(), words);
        assert!(
            serde_json::from_str::<Finding>(&json.replace(r#""role""#, r#""run":null,"role""#))
                .is_err()
        );
    }

    #[test]
    fn a_proposal_is_written_as_proposed_and_decided() {
        let json = format!(
            r#"{{"proposed":{},"decision":{}}}"#,
            proposed(&format!(r#""{ID}","{LATER}""#), "null"),
            decision("accepted", r#""3f9a0c1""#)
        );
        let read: Proposal = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        // The proposed change holds no decision, so the event that proposes it cannot decide it.
        let mut with_decision = proposed(&format!(r#""{ID}""#), "null");
        with_decision.pop();
        with_decision.push_str(r#","decision":null}"#);
        assert!(serde_json::from_str::<ProposedChange>(&with_decision).is_err());
        let words = r#"["accepted","edited","rejected"]"#;
        let verdicts: Vec<ProposalVerdict> = serde_json::from_str(words).unwrap();
        assert_eq!(serde_json::to_string(&verdicts).unwrap(), words);
        assert_eq!(
            kinds_without_fields::<Target>(),
            ["beyond", "carried"].into()
        );
        assert_covers(target());
    }

    #[test]
    fn a_proposal_for_the_own_instruction_file_belongs_to_no_project() {
        let json = proposed(&format!(r#""{ID}""#), "null")
            .replace(&format!(r#""project":"{ID}""#), r#""project":null"#)
            .replace(
                r#"{"kind":"step","workflow":"episode","step":"render"}"#,
                r#"{"kind":"carried"}"#,
            );
        let read: ProposedChange = serde_json::from_str(&json).unwrap();
        assert_eq!(read.project, None);
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
    }

    #[test]
    fn a_proposal_rests_on_its_findings() {
        assert!(ProposedChange::new(change(&format!(r#""{ID}""#), "null")).is_ok());
        for findings in [
            String::new(),
            format!(r#""{LATER}","{ID}""#),
            format!(r#""{ID}","{ID}""#),
        ] {
            assert_eq!(
                ProposedChange::new(change(&findings, "null")).err(),
                Some(FindingError::Findings),
                "{findings}"
            );
        }
    }

    #[test]
    fn a_revert_undoes_another_proposal() {
        let one = format!(r#""{ID}""#);
        let reverts = |id: &str| {
            serde_json::from_str::<ProposedChange>(&proposed(&one, &format!(r#""{id}""#)))
        };
        assert!(reverts(LATER).is_ok());
        assert!(reverts(ID).is_err());
        let fields = change(&one, "null");
        let itself = ProposedChangeFields {
            reverts: Some(fields.id),
            ..fields
        };
        assert_eq!(
            ProposedChange::new(itself).err(),
            Some(FindingError::Reverts)
        );
    }

    #[test]
    fn a_person_decides_and_a_rejection_changes_nothing() {
        let read = |json: &str| serde_json::from_str::<ProposalDecision>(json);
        assert!(read(&decision("rejected", "null")).is_ok());
        assert!(read(&decision("edited", "null")).is_ok());
        let fields: ProposalDecisionFields =
            serde_json::from_str(&decision("rejected", r#""3f9a0c1""#)).unwrap();
        assert_eq!(ProposalDecision::new(fields), Err(FindingError::Commit));
        let person = format!(r#"{{"kind":"person","person":"{ID}"}}"#);
        for by in [
            r#"{"kind":"rule","rule":"accept-all"}"#.to_owned(),
            format!(r#"{{"kind":"agent","agent":"{ID}"}}"#),
            r#"{"kind":"schedule","schedule":"nightly"}"#.to_owned(),
            format!(r#""{ID}""#),
        ] {
            let json = decision("accepted", "null").replace(&person, &by);
            assert!(read(&json).is_err(), "{by}");
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_finding_survives_its_text(finding in finding()) {
            let json = serde_json::to_string(&finding).unwrap();
            prop_assert_eq!(serde_json::from_str::<Finding>(&json).unwrap(), finding);
        }

        #[test]
        fn reading_a_proposed_change_keeps_its_rules(fields in any_proposed_change_fields()) {
            let json = serde_json::to_string(&fields).unwrap();
            let read = serde_json::from_str::<ProposedChange>(&json);
            match ProposedChange::new(fields) {
                Ok(change) => prop_assert_eq!(read.unwrap(), change),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        #[test]
        fn reading_a_decision_keeps_its_rule(fields in any_proposal_decision_fields()) {
            let json = serde_json::to_string(&fields).unwrap();
            let read = serde_json::from_str::<ProposalDecision>(&json);
            match ProposalDecision::new(fields) {
                Ok(decision) => prop_assert_eq!(read.unwrap(), decision),
                Err(_) => prop_assert!(read.is_err()),
            }
        }
    }
}
