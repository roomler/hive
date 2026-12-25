//! Findings and proposals (`docs/concepts/analyser.md`, `docs/concepts/optimizer.md`).
//!
//! A finding is a fact from one run or from several, with its evidence. It is recorded once and
//! never changes, so [`Finding`] is a leaf type: the facts of the event finding recorded. Who
//! recorded it (a detector as a rule, the diagnosis as an agent) and when are the envelope's, and
//! so is the one run it comes from; the runs of a finding over several, and the agent it concerns,
//! are its own. Its evidence is in the record: the numbers it rests on, each a measure by its name
//! ([`Number`]), and the events it rests on, by id. The fact and the evidence in words are bodies,
//! which a finding may hold beside them.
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

use crate::account::Share;
use crate::body::BodyRef;
use crate::check::checked_by;
use crate::cost::{Count, Money};
use crate::decider::PersonDecider;
use crate::event::EventId;
use crate::id::{AgentId, ExternalId, ProjectId, RunId, WorkspaceId, define_id};
use crate::name::{SwarmName, WorkflowName, WorkflowStepName, define_name};
use crate::spine::AgentRole;
use crate::time::{Duration, Timestamp};

define_id! {
    /// The id of a finding.
    FindingId
}

define_id! {
    /// The id of a proposal.
    ProposalId
}

/// A fact from one run or from several, with its evidence: the facts of the event finding
/// recorded, in the second version of the kind. A leaf type.
///
/// Findings are kept per workflow, step and role, so that a proposal can be weighted by how often
/// its finding recurs. The role is one of Hive, or one that a harness reported for a worker it
/// started, since the detectors run on runs started by hand as well. A finding about one run sits
/// in that run and names it in the envelope alone, as a detector's always does. A diagnosis over
/// many runs sits in a run of its own, so a finding of it about one run names that run here, which
/// is then not the envelope's run, and only the diagnosis names one run. A finding over several
/// names them here, two or more, ascending and each once, and a finding in an envelope with no run
/// names two or more, or none ([`Finding::rules`]). The agent it concerns is named here, since the
/// envelope's agent is the one that found it, the diagnosis.
///
/// Its evidence is in the record: the numbers it rests on, each a measure by its name, each name
/// once and at most [`Finding::NUMBERS_MOST`] of them, and first the number that it states; the
/// count of every event it rests on; the events it rests on, by id, ascending and each once, every
/// one of them where it rests on [`Finding::EVENTS_MOST`] or fewer, and that many where it rests
/// on more, which the detector or the diagnosis that found it chooses; and what it is about by the
/// name that a harness gave it, such as a tool or the spelling of a model. The fact in words and
/// the evidence in words are bodies, which only the store makes once the sanitizer passed them, so
/// a finding may hold neither: a detector's sentence is made from the record by the detector and
/// is not stored. A finding holds a number or a statement at least ([`Finding::evidence`]).
///
/// The first version of the kind held the statement and the evidence as bodies alone, and is read
/// as this one with no number, no event, a count of 0, since it counted none, and both bodies.
/// Serialised as
/// `{"id":"<id>","about":"cost","class":null,"step":null,"role":{"kind":"role","role":"coordinator"},"agent":null,"runs":[],"numbers":[{"name":"share","value":{"kind":"share","share":420000}}],"events":["<id>"],"rests_on":1,"subject":null,"statement":null,"evidence":null}`.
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
    /// The agent it concerns, or `None`.
    pub agent: Option<AgentId>,
    /// The runs it spans: two or more for a finding over several, ascending and each once; one,
    /// which is not the envelope's run, for a finding about one run that a diagnosis over many
    /// found in a run of its own, and for no other; and none for a finding about the run that the
    /// envelope names, or about no run.
    #[schemars(extend("uniqueItems" = true))]
    pub runs: Vec<RunId>,
    /// The numbers it rests on, each a measure by its name, each name once and at most 32 of them
    /// ([`Finding::NUMBERS_MOST`]), and first the number that it states. None for a finding that
    /// says what it found in its statement alone.
    #[schemars(length(max = 32))]
    pub numbers: Vec<Number>,
    /// The events it rests on, by id, ascending and each once: every one of them where it rests on
    /// 32 or fewer, and 32 of them where it rests on more, which the detector or the diagnosis that
    /// found it chooses ([`Finding::EVENTS_MOST`]). So it names the lesser of `rests_on` and 32.
    #[schemars(length(max = 32), extend("uniqueItems" = true))]
    pub events: Vec<EventId>,
    /// How many events it rests on in all, those it names and those beyond 32 that it does not.
    /// 0 says that no event was counted: for a finding that rests on its numbers or its statement
    /// alone, and for one of the first version of the kind, which did not count its events.
    pub rests_on: Count,
    /// What it is about by the name that a harness or another outside system gave it, such as a
    /// tool or the spelling of a model, or `None`.
    pub subject: Option<ExternalId>,
    /// The fact, in words, as a body, or `None` where the record says it alone.
    pub statement: Option<BodyRef>,
    /// The numbers it rests on, in words, as a body, or `None`. It may come without a statement,
    /// beside the numbers that it puts in words.
    pub evidence: Option<BodyRef>,
}

impl Finding {
    /// The most events that a finding names. A finding that rests on more names this many of
    /// them, which the detector or the diagnosis that found it chooses, and counts them all in
    /// [`Finding::rests_on`].
    pub const EVENTS_MOST: usize = 32;

    /// The most numbers that a finding holds.
    pub const NUMBERS_MOST: usize = 32;

    /// The rule of a finding's runs, given the run that its event sits in and who found it: none;
    /// two and more, ascending and each once; or one, only where the diagnosis found it in a run
    /// that is not that one (`docs/concepts/analyser.md`, guard rails). A finding about the run
    /// it sits in names none, since the envelope names it, so a detector's finding about one run
    /// names none, and a finding in an envelope with no run names two or more, or none.
    pub fn rules(&self, sits_in: Option<RunId>, by: Finder) -> Result<(), FindingError> {
        let ascending = self.runs.windows(2).all(|pair| pair[0] < pair[1]);
        let one = match self.runs.as_slice() {
            [run] => by != Finder::Diagnosis || sits_in.is_none_or(|own| own == *run),
            _ => false,
        };
        if one || !ascending {
            return Err(FindingError::Runs);
        }
        Ok(())
    }

    /// The rules of what a finding rests on: a number or a statement at least; each measure named
    /// once, and at most [`Finding::NUMBERS_MOST`] of them; and the events ascending and each
    /// once, exactly the lesser of [`Finding::rests_on`] and [`Finding::EVENTS_MOST`] of them, so
    /// that a finding names every event it rests on up to that bound, never fewer and never more.
    pub fn evidence(&self) -> Result<(), FindingError> {
        if self.numbers.is_empty() && self.statement.is_none() {
            return Err(FindingError::Unsaid);
        }
        let mut names: Vec<&MeasureName> = self.numbers.iter().map(|number| &number.name).collect();
        names.sort_unstable();
        let twice = names.windows(2).any(|pair| pair[0] == pair[1]);
        if twice || self.numbers.len() > Self::NUMBERS_MOST {
            return Err(FindingError::Numbers);
        }
        let ascending = self.events.windows(2).all(|pair| pair[0] < pair[1]);
        let counted = usize::try_from(self.rests_on.get()).unwrap_or(usize::MAX);
        if !ascending || self.events.len() != counted.min(Self::EVENTS_MOST) {
            return Err(FindingError::Events);
        }
        Ok(())
    }
}

define_name! {
    /// The name of a measure of a finding, which the detector or the diagnosis that found it
    /// gives, once in a finding, such as `share` or `cache_read_share`. A label: it says what the
    /// number is to a reader and to the words of its detector.
    MeasureName
}

/// One number that a finding rests on: the name of the measure and its value. A leaf type.
/// Serialised as `{"name":"share","value":{"kind":"share","share":420000}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Number {
    /// The name of the measure.
    pub name: MeasureName,
    /// Its value.
    pub value: Measure,
}

/// The value of a measure, with its unit: money, a span of time, tokens, a count, or a share in
/// parts per million. A leaf type. Serialised with its kind:
/// `{"kind":"money","money":70420000}` (micro-dollars), `{"kind":"duration","duration":5460000}`
/// (milliseconds), `{"kind":"tokens","tokens":81303}`, `{"kind":"count","count":664}` or
/// `{"kind":"share","share":308000}` (parts per million, at most the whole).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Measure {
    /// Money.
    Money {
        /// The amount.
        money: Money,
    },
    /// A span of time.
    Duration {
        /// The span.
        duration: Duration,
    },
    /// Tokens of a model.
    Tokens {
        /// How many.
        tokens: Count,
    },
    /// A count of things, such as requests or sessions.
    Count {
        /// How many.
        count: Count,
    },
    /// A share of a whole.
    Share {
        /// The share, in parts per million.
        share: Share,
    },
}

/// Who found a finding or made a proposal, as the envelope of its event says: a detector, which is
/// a rule and the actor, or the diagnosis, which is the envelope's agent and names no actor
/// (`docs/concepts/analyser.md`, two passes).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Finder {
    /// A detector: a rule over events, which Hive runs on every run.
    Detector {
        /// The project that declares the detector, or `None` for one of the installation's own,
        /// the ones that ship with Hive among them.
        project: Option<ProjectId>,
    },
    /// The diagnosis: an agent that Hive starts in the run it examines, or in a run of its own
    /// for a diagnosis over many runs.
    Diagnosis,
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
    /// by nobody else, so only a detector of the installation's own makes one
    /// ([`ProposedChangeFields::made_by`]). Serialised as its fields,
    /// `{"id":"<id>","project":"<id>","target":{"kind":"beyond"},"findings":["<id>"],"diff":"sha256:...","effect":"sha256:...","saving_per_day":null,"reverts":null}`,
    /// and with `"repository":"..."` at its end where it names one.
    ProposedChange(ProposedChangeFields) = "ProposedChangeFields", FindingError
}

/// The fields of a proposed change, as they are written. [`ProposedChange::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposedChangeFields {
    /// The proposal's id.
    pub id: ProposalId,
    /// The project it is listed in, or `None` for a proposal for the person's own instruction
    /// file. It is a fact of its own beside the project of the detector that made it, which the
    /// actor names: a detector is inherited down the tree, and a proposal can move a fact to a
    /// parent, so the two can differ.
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
    /// The repository in which the file of the diff lies, by the full id of its first commit: the one
    /// at which the first parents of the commit that is checked out end. Every clone and every worktree
    /// that has the same history checked out gives the same one, and a history that was merged in does
    /// not change it. It is left out, and never `null`, where nobody can say: for a file in no
    /// repository, and in a shallow clone, whose oldest commit only looks like a first one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "ExternalId")]
    pub repository: Option<ExternalId>,
}

impl ProposedChangeFields {
    /// The rule of who made the proposal: one for the person's own file, which names no project,
    /// comes from a detector of the installation's own. Such a proposal never comes from a
    /// project's agents nor from a detector that a project added (`docs/concepts/optimizer.md`,
    /// guard rails), and every agent sits in a run, and every run is of a project. That the
    /// project of the detector and the project of the proposal lie on one line of the tree is
    /// held by the projection, which has the tree.
    pub fn made_by(&self, by: Finder) -> Result<(), FindingError> {
        if self.project.is_none() && by != (Finder::Detector { project: None }) {
            return Err(FindingError::OwnFile);
        }
        Ok(())
    }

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
    /// A decision that rejects the proposal has no commit, and names the workspace in whose
    /// repository the commit lies only with its commit. Serialised as
    /// `{"by":{"kind":"person","person":"<id>"},"at":"...","verdict":"accepted","commit":"3f9a0c1","workspace":"<id>"}`.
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
    /// The workspace in whose repository the commit lies, or `None` where the source does not know
    /// it. Only a commit names one.
    pub workspace: Option<WorkspaceId>,
}

impl ProposalDecisionFields {
    /// The rules of a decision: a rejection changes nothing, so it has no commit, and a workspace
    /// comes only with the commit whose repository it names.
    fn check(&self) -> Result<(), FindingError> {
        let rejected_with_commit =
            self.verdict == ProposalVerdict::Rejected && self.commit.is_some();
        if rejected_with_commit || (self.workspace.is_some() && self.commit.is_none()) {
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
    /// A rejected proposal with a commit, or a decision that names a workspace and no commit.
    Commit,
    /// A finding that names one run, where a detector found it, where its envelope names no run
    /// or the same run, or its runs twice or out of order.
    Runs,
    /// A proposal for the person's own file, which names no project, that a rule of a project or
    /// an agent made.
    OwnFile,
    /// A finding with no number and no statement.
    Unsaid,
    /// A finding that names a measure twice, or holds more than 32 numbers.
    Numbers,
    /// A finding whose events are out of order or one twice, or that names fewer or more of them
    /// than the lesser of what it rests on and 32.
    Events,
}

impl fmt::Display for FindingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Findings => "a proposal names its findings, at least one, each once, in order",
            Self::Reverts => "a proposal reverts another proposal",
            Self::Commit => {
                "a rejected proposal has no commit, and a decision names a workspace only with its commit"
            }
            Self::Runs => {
                "a finding names the runs it spans: none, or two and more, ascending and each once, or one that is not the run it sits in for a finding of the diagnosis alone"
            }
            Self::OwnFile => {
                "a proposal for the person's own file names no project and comes from a detector of the installation's own, never from a rule of a project or from an agent"
            }
            Self::Unsaid => "a finding holds a number or a statement at least",
            Self::Numbers => "a finding names each measure once, and at most 32 of them",
            Self::Events => {
                "a finding names the events it rests on ascending and each once: every one of them where it rests on 32 or fewer, and 32 of them where it rests on more"
            }
        })
    }
}

impl std::error::Error for FindingError {}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::strategy::{
        any_finding, any_proposal_decision_fields, any_proposed_change_fields, assert_covers,
        config, finding, kinds_without_fields, measure, target,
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
            r#"{{"by":{{"kind":"person","person":"{ID}"}},"at":"2026-12-06T15:25:00.000Z","verdict":"{verdict}","commit":{commit},"workspace":null}}"#
        )
    }

    fn change(findings: &str, reverts: &str) -> ProposedChangeFields {
        serde_json::from_str(&proposed(findings, reverts)).unwrap()
    }

    #[test]
    fn a_finding_is_written_with_what_it_is_about() {
        let json = format!(
            r#"{{"id":"{ID}","about":"reliability","class":"environment","step":{{"workflow":"episode","step":"render"}},"role":{{"kind":"role","role":"coordinator"}},"agent":"{LATER}","runs":["{ID}","{LATER}"],"numbers":[{{"name":"retries","value":{{"kind":"count","count":4}}}}],"events":["{ID}","{LATER}"],"rests_on":9,"subject":"Bash","statement":"{BODY}1","evidence":"{BODY}2"}}"#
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
    fn a_finding_spans_no_run_of_its_own_or_two_and_more_in_order() {
        let found = |runs: &str| {
            let json = format!(
                r#"{{"id":"{ID}","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[{runs}],"numbers":[],"events":[],"rests_on":0,"subject":null,"statement":"{BODY}1","evidence":"{BODY}2"}}"#
            );
            serde_json::from_str::<Finding>(&json).unwrap()
        };
        let with_runs =
            |runs: &str| found(runs).rules(Some(ID.parse().unwrap()), Finder::Diagnosis);
        // Only the diagnosis, in a run of its own, names one run, and a detector's finding about
        // one run sits in it and names none.
        let one = format!(r#""{LATER}""#);
        let project = Some(LATER.parse().unwrap());
        for by in [
            Finder::Detector { project: None },
            Finder::Detector { project },
        ] {
            for sits_in in [Some(ID.parse().unwrap()), None] {
                assert_eq!(
                    found(&one).rules(sits_in, by),
                    Err(FindingError::Runs),
                    "a finding of {by:?} in the run {sits_in:?} that names the one run {LATER} passes Finding::rules. A detector's finding about one run sits in that run and names none, and only the diagnosis over many runs names one: hold that in Finding::rules in src/finding/mod.rs and refuse a breach with FindingError::Runs"
                );
                assert_eq!(found("").rules(sits_in, by), Ok(()));
                assert_eq!(
                    found(&format!(r#""{ID}","{LATER}""#)).rules(sits_in, by),
                    Ok(())
                );
            }
        }
        assert_eq!(
            found(&one).rules(None, Finder::Diagnosis),
            Err(FindingError::Runs),
            "a finding of the diagnosis in an envelope with no run names one run. The diagnosis sits in a run, and a finding in an envelope with no run names two or more, or none: hold that in Finding::rules in src/finding/mod.rs"
        );
        assert_eq!(with_runs(""), Ok(()));
        assert_eq!(with_runs(&format!(r#""{ID}","{LATER}""#)), Ok(()));
        assert_eq!(
            with_runs(&format!(r#""{LATER}""#)),
            Ok(()),
            "a finding about one run other than the run it sits in is refused. A diagnosis over many runs sits in a run of its own and names the one run of its finding here: admit it in Finding::rules in src/finding/mod.rs"
        );
        for runs in [
            format!(r#""{ID}""#),
            format!(r#""{LATER}","{ID}""#),
            format!(r#""{ID}","{ID}""#),
            format!(r#""{ID}","{LATER}","{LATER}""#),
        ] {
            assert_eq!(
                with_runs(&runs),
                Err(FindingError::Runs),
                "a finding in the run {ID} with the runs [{runs}] passes Finding::rules. A finding about the run it sits in names it in the envelope alone, and one over several names two or more, ascending and each once: hold that in Finding::rules in src/finding/mod.rs and refuse a breach with FindingError::Runs"
            );
        }
    }

    /// A finding with what it rests on, and no statement and no evidence.
    fn rests(numbers: &str, events: &str, rests_on: u64, statement: &str) -> Finding {
        let json = format!(
            r#"{{"id":"{ID}","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"numbers":[{numbers}],"events":[{events}],"rests_on":{rests_on},"subject":null,"statement":{statement},"evidence":null}}"#
        );
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn a_finding_holds_its_numbers_each_with_its_unit() {
        let values = [
            r#"{"kind":"money","money":70420000}"#,
            r#"{"kind":"duration","duration":5460000}"#,
            r#"{"kind":"tokens","tokens":81303}"#,
            r#"{"kind":"count","count":664}"#,
            r#"{"kind":"share","share":0}"#,
            r#"{"kind":"share","share":1000000}"#,
        ];
        for value in values {
            let number = format!(r#"{{"name":"cache_read_share","value":{value}}}"#);
            let read: Number = serde_json::from_str(&number).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), number);
        }
        let json = format!(
            r#"{{"id":"{ID}","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"numbers":[{{"name":"share","value":{{"kind":"share","share":420000}}}}],"events":["{ID}"],"rests_on":1,"subject":"claude-opus-4-5","statement":null,"evidence":null}}"#
        );
        let read: Finding = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&read).unwrap(), json);
        assert_eq!(read.evidence(), Ok(()));
        for value in [
            r#"{"kind":"share","share":1000001}"#,
            r#"{"kind":"money","count":4}"#,
            r#"{"kind":"count","count":4,"tokens":4}"#,
            r#"{"kind":"percent","percent":42}"#,
            r#"{"kind":"count","count":-1}"#,
            r#"{"kind":"count","count":9007199254740992}"#,
            r#"{"kind":"duration","duration":1.5}"#,
            "4",
        ] {
            let number = format!(r#"{{"name":"share","value":{value}}}"#);
            assert!(
                serde_json::from_str::<Number>(&number).is_err(),
                "the number {number} is read. A measure holds its unit by its kind and a value of that unit alone: hold that in Measure in src/finding/mod.rs"
            );
        }
        for name in ["", "Share", "cache read", "a/b"] {
            let number = format!(r#"{{"name":"{name}","value":{{"kind":"count","count":4}}}}"#);
            assert!(serde_json::from_str::<Number>(&number).is_err(), "{name}");
        }
        assert_covers(measure());
    }

    #[test]
    fn a_finding_rests_on_a_number_or_a_statement_and_on_its_events_in_order() {
        let share = r#"{"name":"share","value":{"kind":"share","share":420000}}"#;
        let count = r#"{"name":"requests","value":{"kind":"count","count":664}}"#;
        let (one, two) = (format!(r#""{ID}""#), format!(r#""{ID}","{LATER}""#));
        let statement = format!(r#""{BODY}1""#);
        assert_eq!(rests(share, &two, 2, "null").evidence(), Ok(()));
        assert_eq!(rests("", "", 0, &statement).evidence(), Ok(()));
        assert_eq!(
            rests(&format!("{share},{count}"), "", 0, "null").evidence(),
            Ok(())
        );
        assert_eq!(
            rests("", &one, 1, "null").evidence(),
            Err(FindingError::Unsaid),
            "a finding with no number and no statement passes Finding::evidence. It says what it found by a number or in words: hold that in Finding::evidence in src/finding/mod.rs and refuse a breach with FindingError::Unsaid"
        );
        assert_eq!(
            rests(&format!("{share},{share}"), "", 0, "null").evidence(),
            Err(FindingError::Numbers),
            "a finding that names the measure share twice passes Finding::evidence. Each measure is named once: hold that in Finding::evidence in src/finding/mod.rs and refuse a breach with FindingError::Numbers"
        );
        let other_share = r#"{"name":"share","value":{"kind":"count","count":3}}"#;
        assert_eq!(
            rests(&format!("{share},{count},{other_share}"), "", 0, "null").evidence(),
            Err(FindingError::Numbers)
        );
        let measures = |n: usize| -> String {
            (0..n)
                .map(|at| format!(r#"{{"name":"m{at}","value":{{"kind":"count","count":{at}}}}}"#))
                .collect::<Vec<_>>()
                .join(",")
        };
        assert_eq!(
            rests(&measures(Finding::NUMBERS_MOST), "", 0, "null").evidence(),
            Ok(())
        );
        assert_eq!(
            rests(&measures(Finding::NUMBERS_MOST + 1), "", 0, "null").evidence(),
            Err(FindingError::Numbers),
            "a finding that holds 33 numbers, each named once, passes Finding::evidence. It holds at most 32: hold that in Finding::evidence in src/finding/mod.rs and refuse a breach with FindingError::Numbers"
        );
        for (events, what) in [
            (format!(r#""{LATER}","{ID}""#), "out of order"),
            (format!(r#""{ID}","{ID}""#), "one twice"),
        ] {
            assert_eq!(
                rests(share, &events, 2, "null").evidence(),
                Err(FindingError::Events),
                "a finding whose events are {what} ([{events}]) passes Finding::evidence. It names the events it rests on ascending and each once: hold that in Finding::evidence in src/finding/mod.rs and refuse a breach with FindingError::Events"
            );
        }
    }

    /// Ids of events, ascending: the first `n` of them.
    fn ascending(n: usize) -> String {
        (0..n)
            .map(|at| format!(r#""019af463-8f9b-7001-8203-{at:012x}""#))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A finding names every event it rests on where it rests on 32 or fewer, and 32 of them where
    /// it rests on more: never fewer and never more. A count of 0 names none, as a finding of the
    /// first version reads.
    #[test]
    fn a_finding_names_the_events_it_rests_on_up_to_32() {
        let share = r#"{"name":"share","value":{"kind":"share","share":420000}}"#;
        let most = Finding::EVENTS_MOST;
        for (named, rests_on) in [
            (0, 0),
            (1, 1),
            (2, 2),
            (most - 1, 31),
            (most, 32),
            (most, 40),
            (most, crate::cost::MAX_EXACT),
        ] {
            assert_eq!(
                rests(share, &ascending(named), rests_on, "null").evidence(),
                Ok(()),
                "{named} events, resting on {rests_on}"
            );
        }
        for (named, rests_on) in [
            (0, 1),
            (0, 325),
            (1, 2),
            (3, 581),
            (most - 1, 32),
            (most - 1, 40),
            (most - 1, crate::cost::MAX_EXACT),
        ] {
            assert_eq!(
                rests(share, &ascending(named), rests_on, "null").evidence(),
                Err(FindingError::Events),
                "a finding that names {named} events and rests on {rests_on} passes Finding::evidence. It names every event it rests on up to 32, and 32 where it rests on more, never fewer: hold that in Finding::evidence in src/finding/mod.rs and refuse a breach with FindingError::Events"
            );
        }
        for (named, rests_on) in [(1, 0), (2, 1), (most, 31), (most + 1, 33), (most + 1, 40)] {
            assert_eq!(
                rests(share, &ascending(named), rests_on, "null").evidence(),
                Err(FindingError::Events),
                "a finding that names {named} events and rests on {rests_on} passes Finding::evidence. It names no more events than it rests on, and at most 32: hold that in Finding::evidence in src/finding/mod.rs and refuse a breach with FindingError::Events"
            );
        }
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
    fn only_a_detector_of_the_installation_proposes_for_the_own_file() {
        let listed = change(&format!(r#""{ID}""#), "null");
        let own = ProposedChangeFields {
            project: None,
            ..listed.clone()
        };
        let project = Some(LATER.parse().unwrap());
        let installation = Finder::Detector { project: None };
        let of_project = Finder::Detector { project };
        for by in [installation, of_project, Finder::Diagnosis] {
            assert_eq!(listed.made_by(by), Ok(()), "{by:?}");
        }
        assert_eq!(own.made_by(installation), Ok(()));
        for by in [of_project, Finder::Diagnosis] {
            assert_eq!(
                own.made_by(by),
                Err(FindingError::OwnFile),
                "a proposal for the person's own file made by {by:?} passes. It comes from a detector of the installation's own only: hold that in ProposedChangeFields::made_by in src/finding/mod.rs"
            );
        }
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
        let in_workspace = decision("accepted", r#""3f9a0c1""#)
            .replace(r#""workspace":null"#, &format!(r#""workspace":"{LATER}""#));
        let read_back = read(&in_workspace).unwrap();
        assert_eq!(serde_json::to_string(&read_back).unwrap(), in_workspace);
        for verdict in ["accepted", "edited", "rejected"] {
            let alone = decision(verdict, "null")
                .replace(r#""workspace":null"#, &format!(r#""workspace":"{LATER}""#));
            let fields: ProposalDecisionFields = serde_json::from_str(&alone).unwrap();
            assert_eq!(
                ProposalDecision::new(fields),
                Err(FindingError::Commit),
                "a decision {verdict} that names a workspace and no commit is made. A workspace says in which repository the commit lies, so only a commit names one: hold that in ProposalDecisionFields::check in src/finding/mod.rs and refuse a breach with FindingError::Commit"
            );
        }
        let person = format!(r#"{{"kind":"person","person":"{ID}"}}"#);
        for by in [
            r#"{"kind":"rule","rule":"accept-all","project":null}"#.to_owned(),
            format!(r#"{{"kind":"agent","agent":"{ID}"}}"#),
            r#"{"kind":"schedule","schedule":"nightly","project":null}"#.to_owned(),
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

        /// The evidence of any finding keeps its rules exactly where a number or a statement is
        /// there, no measure is named twice and there are at most 32, and the events are ascending
        /// and each once, as many as it rests on up to 32.
        #[test]
        fn the_evidence_of_a_finding_keeps_its_rules(found in any_finding()) {
            let said = !found.numbers.is_empty() || found.statement.is_some();
            let names: BTreeSet<&MeasureName> = found.numbers.iter().map(|n| &n.name).collect();
            let once = names.len() == found.numbers.len() && names.len() <= 32;
            let events: BTreeSet<EventId> = found.events.iter().copied().collect();
            let in_order = events.iter().eq(found.events.iter());
            let named = u64::try_from(found.events.len()).unwrap();
            let counted = named == found.rests_on.get().min(32);
            prop_assert_eq!(found.evidence().is_ok(), said && once && in_order && counted);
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
